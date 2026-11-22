# Build, capture and compare one design screen in one step (run from Windows):
#
#   tooling\design\run.ps1 -Screen 04 -Package amity-gallery [-Size 2880x2360] [-Wait 3]
#                          [-Client "/work/target/release/amity-gallery --bare"]
#                          [-Env "NAME=VALUE","NAME=VALUE"] [-Layers 1] [-Save] [-Crop "x0,y0,x1,y1"] [-All]
#
# Prints the build errors if the build fails; otherwise the difference to the reference
# and the parts that are off by more than a pixel (-All prints every part).
param(
    [Parameter(Mandatory)] [string] $Screen,
    [string[]] $Package = @(),
    [string] $Size = '2880x1800',
    [string] $Wait = '3',
    [string] $Client = '',
    [string[]] $Env = @(),
    # How many of the shell's surfaces must have drawn (2: the desktop and the taskbar).
    [string] $Layers = '',
    [string] $Crop = '',
    [switch] $Save,
    [switch] $All,
    [switch] $NoBuild
)
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$dev = '/mnt/f/AmityOS/tooling/dev.sh'

if (-not $NoBuild -and $Package.Count -gt 0) {
    $packages = ($Package | ForEach-Object { "-p $_" }) -join ' '
    $build = wsl -d Ubuntu-24.04 -u root -- bash $dev cargo build --release $packages.Split(' ') 2>&1
    if ($LASTEXITCODE -ne 0) {
        $build | Select-String -Pattern '^(error|warning: unused)|^\s+-->' -Context 0, 12 |
            Select-Object -First 12 | ForEach-Object { $_.ToString() }
        Write-Output 'BUILD FAILED'
        exit 1
    }
    $build | Select-String -Pattern '^warning' -Context 0, 6 | Select-Object -First 6 | ForEach-Object { $_.ToString() }
}

$capture = "/mnt/f/AmityOS/.cache/tmp/captures/$Screen.ppm"
$arguments = @('tooling/design_capture.sh', $capture, '-s', $Size, '-w', $Wait)
foreach ($pair in $Env) { $arguments += @('-e', $pair) }
if ($Layers) { $arguments += @('-l', $Layers) }
# How the screen is reached in the running build, if it is not there from the start.
if (Test-Path (Join-Path $PSScriptRoot "steps\$Screen.txt")) {
    $arguments += @('-t', "/mnt/f/AmityOS/tooling/design/steps/$Screen.txt")
}
if ($Client) { $arguments += '--'; $arguments += $Client.Split(' ') }
New-Item -ItemType Directory -Force (Join-Path $root '.cache\tmp\captures') | Out-Null
$result = wsl -d Ubuntu-24.04 -u root -- bash $dev run bash @arguments 2>&1
$result | Select-Object -Last 6
if (-not ($result -match 'CAPTURED')) { exit 1 }

$compare = @('-X', 'utf8', '-B', '-W', 'ignore', (Join-Path $root 'tooling\design\compare.py'), $Screen,
    (Join-Path $root ".cache\tmp\captures\$Screen.ppm"))
$probes = Join-Path $root "tooling\design\probes\$Screen.txt"
if (Test-Path $probes) { $compare += @('--probes', $probes) }
if ($Crop) { $compare += @('--crop', $Crop) }
if ($Save) { $compare += '--save' }
$report = python @compare 2>&1
if ($All) { $report } else {
    # The summary, then the parts that are off (at most 45 lines of them).
    $report | Where-Object { $_ -match 'mean difference|largest|saved' }
    $report | Where-Object { $_ -match '<<<' } | Select-Object -First 45 |
        ForEach-Object { if ($_.Length -gt 170) { $_.Substring(0, 170) } else { $_ } }
}
