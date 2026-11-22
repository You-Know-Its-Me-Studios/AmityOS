# The AmityOS prompt (design screenshot 17): the folder's name in violet, the Git branch in
# blue, a red cross after a command that failed, then "❯". Sourced from ~/.bashrc; remove
# that line to keep your own.
__amity_branch_name=
__amity_ps1() {
    local status=$?
    __amity_branch_name=$(git symbolic-ref --short HEAD 2>/dev/null || git rev-parse --short HEAD 2>/dev/null)
    # The branch goes in by name, not into the prompt's text: a branch name cannot run
    # anything when the prompt is shown.
    PS1='\[\e[35m\]\W\[\e[0m\]'
    [ -n "$__amity_branch_name" ] && PS1+=' \[\e[34m\]${__amity_branch_name}\[\e[0m\]'
    [ "$status" -ne 0 ] && PS1+=' \[\e[31m\]✗\[\e[0m\]'
    PS1+=' ❯ '
    return $status
}
case $- in
    *i*) PROMPT_COMMAND="__amity_ps1${PROMPT_COMMAND:+;$PROMPT_COMMAND}" ;;
esac
