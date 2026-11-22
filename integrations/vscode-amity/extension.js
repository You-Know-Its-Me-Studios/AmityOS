// Amity for VS Code (decision 0006): asks Amity about the workspace, explains a selection or
// the problems of a file, and shows the link to Amity in the status bar, through the
// session's amityd (lib/amityd.js). Nothing is sent but what each command names.
'use strict';

const vscode = require('vscode');
const amityd = require('./lib/amityd');

let output;
let statusItem;
let timer;

function socket() {
  const configured = vscode.workspace.getConfiguration('amity').get('socketPath');
  return amityd.socketPath(configured);
}

function workspaceFolder() {
  const editor = vscode.window.activeTextEditor;
  const folder = editor
    ? vscode.workspace.getWorkspaceFolder(editor.document.uri)
    : (vscode.workspace.workspaceFolders || [])[0];
  return folder && folder.uri.scheme === 'file' ? folder.uri.fsPath : null;
}

async function send(question, title) {
  const path = socket();
  if (!path) {
    vscode.window.showErrorMessage('Amity: this session has no runtime folder, so amityd cannot be reached.');
    return;
  }
  try {
    const answer = await vscode.window.withProgress(
      { location: vscode.ProgressLocation.Notification, title: `Amity: ${title}…` },
      () => amityd.call(path, question)
    );
    output.appendLine(`— ${title}`);
    output.appendLine(amityd.words(answer));
    output.appendLine('');
    output.show(true);
  } catch (error) {
    vscode.window.showErrorMessage(`Amity: amityd cannot be reached (${error.message}). Is it running in this session?`);
  }
}

async function ask() {
  const text = await vscode.window.showInputBox({ prompt: 'Ask Amity', placeHolder: 'Ask Amity to build, fix or explain…' });
  if (!text || !text.trim()) {
    return;
  }
  const editor = vscode.window.activeTextEditor;
  const attachment = editor && editor.document.uri.scheme === 'file' ? editor.document.uri.fsPath : null;
  await send({ op: 'ask', request: amityd.request(text.trim(), { folder: workspaceFolder(), attachment }) }, 'Ask');
}

async function explainSelection() {
  const editor = vscode.window.activeTextEditor;
  if (!editor) {
    return;
  }
  const selected = editor.document.getText(editor.selection) || editor.document.lineAt(editor.selection.active.line).text;
  if (!selected.trim()) {
    vscode.window.showInformationMessage('Amity: select what to explain first.');
    return;
  }
  const where = `${vscode.workspace.asRelativePath(editor.document.uri)}:${editor.selection.start.line + 1}`;
  await send({ op: 'explain', target: { text: `${where}\n${selected}` }, folder: workspaceFolder() }, 'Explain this');
}

async function explainProblems() {
  const editor = vscode.window.activeTextEditor;
  if (!editor) {
    return;
  }
  const problems = vscode.languages.getDiagnostics(editor.document.uri);
  if (problems.length === 0) {
    vscode.window.showInformationMessage('Amity: this file has no problems.');
    return;
  }
  const file = vscode.workspace.asRelativePath(editor.document.uri);
  const lines = problems.slice(0, 50).map((problem) => {
    const severity = ['error', 'warning', 'information', 'hint'][problem.severity] || 'problem';
    const line = problem.range.start.line;
    return `${file}:${line + 1}:${problem.range.start.character + 1}: ${severity}: ${problem.message}\n    ${editor.document.lineAt(line).text.trim()}`;
  });
  await send({ op: 'explain', target: { text: lines.join('\n') }, folder: workspaceFolder() }, 'Explain the problems');
}

async function refreshStatus() {
  const path = socket();
  let words = 'Amity · not running';
  if (path) {
    try {
      words = amityd.statusWords(await amityd.call(path, { op: 'status' }, 5000));
    } catch (_) {
      words = 'Amity · not running';
    }
  }
  statusItem.text = `$(sparkle) ${words}`;
}

function activate(context) {
  output = vscode.window.createOutputChannel('Amity');
  statusItem = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Right, 100);
  statusItem.command = 'amity.ask';
  statusItem.tooltip = 'Ask Amity';
  statusItem.show();
  context.subscriptions.push(
    output,
    statusItem,
    vscode.commands.registerCommand('amity.ask', ask),
    vscode.commands.registerCommand('amity.explainSelection', explainSelection),
    vscode.commands.registerCommand('amity.explainProblems', explainProblems),
    vscode.commands.registerCommand('amity.status', refreshStatus)
  );
  refreshStatus();
  timer = setInterval(refreshStatus, 30000);
}

function deactivate() {
  if (timer) {
    clearInterval(timer);
  }
}

module.exports = { activate, deactivate };
