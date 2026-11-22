# Capture every implemented design screen from the running build and compare it with its
# reference (run from Windows):
#
#   tooling\design\screens.ps1 [-Only 01,07] [-Save] [-NoBuild]
#
# The programs are the ones a session runs and show this computer's state: nothing of a
# reference's content is in them. A screen that is not there from the start is reached
# with keys and presses (tooling\design\steps\NN.txt); a page of Settings by starting
# Settings on it. What is compared is where things stand and how they look; the words and
# numbers on the screen are this system's, not the reference's.
#
# Prints one summary line per screen and the measured parts that are off by more than
# the tolerance.
param(
    [string[]] $Only = @(),
    [switch] $Save,
    [switch] $NoBuild
)
$run = Join-Path $PSScriptRoot 'run.ps1'
$settings = '/work/target/release/amity-settings'
# A window of Settings stands where the references have it.
$place = @('AMITY_COMP_HEADLESS_PLACE=120,40')
$screens = @(
    # The image's own applications, icons and default pins (its data folder).
    @{ Id = '01'; Env = @('XDG_DATA_DIRS=/mnt/f/AmityOS/image/mkosi.extra/usr/share:/usr/share') },
    @{ Id = '02' },
    @{ Id = '05' },
    @{ Id = '09' },
    @{ Id = '14' },
    @{ Id = '10'; Env = $place; Client = "$settings --page about" },
    @{ Id = '20' },
    @{ Id = '22' },
    @{ Id = '23' },
    @{ Id = '15' },
    @{ Id = '24' },
    @{ Id = '25' },
    @{ Id = '26'; Env = @('AMITY_CAPTURE_EMPTY_DESKTOP=1') },
    @{ Id = '27' },
    @{ Id = '04'; Size = '2880x2360'; Client = '/work/target/release/amity-gallery --bare' },
    @{ Id = '07'; Env = $place; Client = "$settings --page amity" },
    @{ Id = '28'; Env = $place; Client = "$settings --page appearance" },
    @{ Id = '29'; Env = $place; Client = "$settings --page desktops" },
    @{ Id = '30'; Env = $place + @('AMITY_COMP_HEADLESS_DISPLAYS=eDP-1:2560x1600@60,1920x1200@60,2560x1600@120:built-in'); Client = "$settings --page displays" },
    @{ Id = '31'; Env = $place; Client = "$settings --page network" },
    @{ Id = '32'; Env = $place; Client = "$settings --page sound" },
    @{ Id = '33'; Env = $place; Client = "$settings --page keyboard" },
    @{ Id = '34'; Env = $place; Client = "$settings --page privacy" },
    @{ Id = '35'; Env = $place; Client = "$settings --page storage" },
    @{ Id = '36'; Env = $place; Client = "$settings --page developer" },
    @{ Id = '37'; Env = $place; Client = "$settings --page updates" },
    @{ Id = '38'; Env = $place; Client = "$settings --page about" },
    # The Editor on the stand-in computer's documents, where the reference has its window.
    @{ Id = '19'; Env = @('AMITY_COMP_HEADLESS_PLACE=60,28', 'AMITY_CAPTURE_EMPTY_DESKTOP=1'); Client = '/mnt/f/AmityOS/tooling/stand-ins/editor-documents' },
    # The file chooser over the Editor, which asks where to save its untitled document.
    @{ Id = '21'; Env = @('AMITY_COMP_HEADLESS_PLACE=12,12'); Client = '/mnt/f/AmityOS/tooling/stand-ins/save-as-documents' },
    # The Terminal in the stand-in computer's projects, where the reference has its window.
    @{ Id = '17'; Env = @('AMITY_COMP_HEADLESS_PLACE=60,28', 'AMITY_CAPTURE_EMPTY_DESKTOP=1'); Client = '/mnt/f/AmityOS/tooling/stand-ins/terminal-projects' },
    # The System Monitor with the stand-in computer's two Amity tasks running.
    @{ Id = '12'; Env = @('AMITY_COMP_HEADLESS_PLACE=80,40', 'AMITY_CAPTURE_EMPTY_DESKTOP=1'); Client = '/mnt/f/AmityOS/tooling/stand-ins/monitor-tasks' },
    # Amity's window with the stand-in computer's conversations.
    @{ Id = '16'; Env = @('AMITY_COMP_HEADLESS_PLACE=60,28', 'AMITY_CAPTURE_EMPTY_DESKTOP=1'); Client = '/mnt/f/AmityOS/tooling/stand-ins/chat-history' },
    # Files in the stand-in computer's project, where the reference has its window.
    @{ Id = '08'; Env = @('AMITY_COMP_HEADLESS_PLACE=80,40', 'AMITY_CAPTURE_EMPTY_DESKTOP=1'); Client = '/mnt/f/AmityOS/tooling/stand-ins/files-project' },
    # The Store on the stand-in computer's remote, kit and toolchains.
    @{ Id = '11'; Env = @('AMITY_COMP_HEADLESS_PLACE=80,40', 'AMITY_CAPTURE_EMPTY_DESKTOP=1'); Client = '/mnt/f/AmityOS/tooling/stand-ins/store-catalog' },
    # The first-run setup's session: the shell starts the setup itself, without a taskbar.
    # Amity Code in the stand-in computer's TypeScript project, with Amity beside it.
    @{ Id = '03'; Env = @('AMITY_COMP_HEADLESS_PLACE=12,12', 'AMITY_CAPTURE_EMPTY_DESKTOP=1'); Client = '/mnt/f/AmityOS/tooling/stand-ins/code-project' },
    @{ Id = '06'; Layers = '1'; Env = @('AMITY_SETUP=1', 'AMITY_SETUP_PROGRAM=/work/target/release/amity-setup', 'AMITY_COMP_HEADLESS_PLACE=200,110', 'AMITY_CAPTURE_EMPTY_DESKTOP=1') }
)

if (-not $NoBuild) {
    $build = wsl -d Ubuntu-24.04 -u root -- bash /mnt/f/AmityOS/tooling/dev.sh cargo build --release `
        -p amity-comp -p amity-shell -p amity-gallery -p amity-settings -p amity-editor -p amity-terminal -p amity-monitor -p amity-chat -p amity-files -p amity-store -p amity-setup -p amity-code 2>&1
    if ($LASTEXITCODE -ne 0) {
        $build | Select-String -Pattern '^(error|warning: unused)|^\s+-->' -Context 0, 12 |
            Select-Object -First 12 | ForEach-Object { $_.ToString() }
        Write-Output 'BUILD FAILED'
        exit 1
    }
}

foreach ($screen in $screens) {
    if ($Only.Count -gt 0 -and $Only -notcontains $screen.Id) { continue }
    $arguments = @{ Screen = $screen.Id; NoBuild = $true; Wait = '3' }
    if ($screen.Size) { $arguments.Size = $screen.Size }
    if ($screen.Env) { $arguments.Env = $screen.Env }
    if ($screen.Layers) { $arguments.Layers = $screen.Layers }
    if ($screen.Client) { $arguments.Client = $screen.Client }
    if ($Save) { $arguments.Save = $true }
    & $run @arguments 2>&1 | Where-Object { "$_" -notmatch '^CAPTURED' } | ForEach-Object {
        $line = "$_"
        if ($line.Length -gt 150) { $line.Substring(0, 150) } else { $line }
    }
}
