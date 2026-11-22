# Amity's window

Design screenshot 16. `apps/chat`, the program `amity-chat`, desktop entry
`org.amityos.Amity` ("Amity"). Checked by `tooling/chat_test.sh`; the comparison is in
`docs/design/verification/`.

## 1. Conversations

Each conversation is a JSON file in `$AMITY_STATE_DIR/chats` (else
`$XDG_STATE_HOME/amity/chats`, else `~/.local/state/amity/chats`): its id (when it began),
title (its first words, at most 48 characters), the workspace it is about and its folder,
the tools Amity may use, and its messages (who, the words, when, who answered, whether
Amity could not be asked). A file is written in one step after every message; one that
cannot be read is left alone and not listed. An id is made a file name of letters, digits
and hyphens only.

The sidebar lists them by when they were last used (Today, Yesterday, This week, Earlier;
"now", "2 min ago", "3h", the day, the date) and can be narrowed to one workspace, or to
Personal. The + button and Ctrl+N begin a new conversation, which is kept once its first
message is sent.

## 2. Asking

Enter sends what is written (Shift+Enter starts a new line). The request goes through
`amityd` (written to the activity log) with the conversation's folder, its tools and the
attached file. While Amity answers, "Amity is answering…" stands under the request. The
answer is kept with the conversation; when Amity could not be asked, the answer says why,
with Try again.

The box's chips: the workspace (Personal or one of the user's projects, as the launcher
finds them); Files, Terminal and Browser, the tools Amity may use; the paperclip, which
attaches a file chosen with the file chooser (amity-portal).

## 3. Answers

Answers are Markdown (amity-markdown): paragraphs with inline code, emphasis and links,
headings, lists and task lists, quotes, rules, and code blocks. A code block shows the file
its info string names (or its language), Copy (to the clipboard), and, in a conversation
about a workspace, Insert into project: the code is written as that file in the
workspace's folder, which must be a relative path inside it, and never over a file that is
there. The user's messages are Markdown too; their code stands in a box of its own.

## 4. For tests

`AMITY_CHAT_STATE_FILE` names a file the window writes what it shows to after every change:
the conversations, the one shown and its messages, the filter, the workspace and tools,
the words being written, whether it waits for Amity, the attached file and the last notice.
