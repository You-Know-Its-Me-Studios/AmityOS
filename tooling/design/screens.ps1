# Capture and compare every implemented design screen (run from Windows):
#
#   tooling\design\screens.ps1 [-Only 01,07] [-Save] [-NoBuild]
#
# Each entry says how its reference state is reached. Prints one summary line per
# screen and the parts that are off by more than the tolerance.
param(
    [string[]] $Only = @(),
    [switch] $Save,
    [switch] $NoBuild
)
$run = Join-Path $PSScriptRoot 'run.ps1'
$settings = '/work/target/release/amity-settings'
$screens = @(
    @{ Id = '01'; Env = @('AMITY_SHELL_FIXTURE=01') },
    @{ Id = '02'; Env = @('AMITY_SHELL_FIXTURE=02') },
    @{ Id = '14'; Env = @('AMITY_SHELL_FIXTURE=14') },
    @{ Id = '15'; Env = @('AMITY_SHELL_FIXTURE=15') },
    @{ Id = '25'; Env = @('AMITY_SHELL_FIXTURE=25') },
    @{ Id = '27'; Env = @('AMITY_SHELL_FIXTURE=27') },
    @{ Id = '04'; Size = '2880x2360'; Client = '/work/target/release/amity-gallery --bare' },
    @{ Id = '07'; Env = @('AMITY_SHELL_FIXTURE=07', 'AMITY_FIXTURE=07', 'AMITY_COMP_HEADLESS_PLACE=120,40'); Client = $settings },
    @{ Id = '28'; Env = @('AMITY_SHELL_FIXTURE=28', 'AMITY_FIXTURE=28', 'AMITY_COMP_HEADLESS_PLACE=120,40'); Client = $settings },
    @{ Id = '33'; Env = @('AMITY_SHELL_FIXTURE=33', 'AMITY_FIXTURE=33', 'AMITY_COMP_HEADLESS_PLACE=120,40'); Client = $settings },
    @{ Id = '35'; Env = @('AMITY_SHELL_FIXTURE=35', 'AMITY_FIXTURE=35', 'AMITY_COMP_HEADLESS_PLACE=120,40'); Client = $settings },
    @{ Id = '36'; Env = @('AMITY_SHELL_FIXTURE=36', 'AMITY_FIXTURE=36', 'AMITY_COMP_HEADLESS_PLACE=120,40'); Client = $settings },
    @{ Id = '38'; Env = @('AMITY_SHELL_FIXTURE=38', 'AMITY_FIXTURE=38', 'AMITY_COMP_HEADLESS_PLACE=120,40'); Client = $settings }
)

if (-not $NoBuild) {
    $build = wsl -d Ubuntu-24.04 -u root -- bash /mnt/f/AmityOS/tooling/dev.sh cargo build --release `
        -p amity-comp -p amity-shell -p amity-gallery -p amity-settings 2>&1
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
    if ($screen.Client) { $arguments.Client = $screen.Client }
    if ($Save) { $arguments.Save = $true }
    & $run @arguments 2>&1 | Where-Object { "$_" -notmatch '^CAPTURED' } | ForEach-Object {
        $line = "$_"
        if ($line.Length -gt 150) { $line.Substring(0, 150) } else { $line }
    }
}
