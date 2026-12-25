# Build Arke from this checkout and start that build, replacing the copy already running.
#
#   pwsh tools/run-arke.ps1
#   pwsh tools/run-arke.ps1 -Release
#   pwsh tools/run-arke.ps1 -NoBuild --background
#   pwsh tools/run-arke.ps1 -ShowConsole
#
# Debug builds are console programs (main.rs), so starting one detached would open a console
# window of its own. The launch hides it unless -ShowConsole asks for it to watch the log. A debug
# copy also keeps its hands off the folder-open registration (ARKE_NO_FOLDER_HANDLER), or every
# folder opened from the shell would start it and bring the console back; -RegisterDebug asks for
# that takeover on purpose.
#
# The running Arke keeps serving launches through its single-instance pipe even after the exe on
# disk is replaced by a build, so a plain rebuild would keep the old code in the resident copy.
# This asks the resident copy of this exe to quit first (`arke --quit`), builds, then starts the
# new exe. The Start menu and sign-in shortcuts point at the same exe, so they pick the new build
# up too.

[CmdletBinding()]
param(
    [ValidateSet("debug", "release")]
    [string]$Profile = "debug",
    [switch]$NoBuild,
    [switch]$Background,
    [switch]$ShowConsole,
    [switch]$RegisterDebug,
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$ArkeArgs
)

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root "target\$Profile\arke.exe"

# Quit the resident copy first: it can't be replaced in the build directory while it runs, and a
# launch would otherwise be handed to it instead of the new build. `Start-Process` keeps its log
# off this one, which Windows PowerShell would otherwise turn into a stopping error.
if (Test-Path $exe) {
    Start-Process -FilePath $exe -ArgumentList "--quit" -Wait -WindowStyle Hidden
}

if (-not $NoBuild) {
    $cargoArgs = @("build", "-p", "arke-app")
    if ($Profile -eq "release") {
        $cargoArgs += "--release"
    }
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }
}

if (-not (Test-Path $exe)) {
    throw "no $exe; run without -NoBuild first"
}

# The folder-open registration belongs to the release copy the shell starts; a debug copy would
# take it over and open a console for every folder.
if ($Profile -eq "debug" -and -not $RegisterDebug) {
    $env:ARKE_NO_FOLDER_HANDLER = "1"
}

$launch = @()
if ($Background) {
    $launch += "--background"
}
if ($ArkeArgs) {
    $launch += $ArkeArgs
}
# Only debug builds are console programs: keep their console hidden unless asked to show it.
# A release build is a GUI program and its window must be launched normally.
$window = if ($ShowConsole -or $Profile -eq "release") { "Normal" } else { "Hidden" }
if ($launch.Count -eq 0) {
    Start-Process -FilePath $exe -WindowStyle $window
} else {
    # One string: an empty array is a null ArgumentList, and each argument keeps its quotes.
    $argLine = $launch -join " "
    Start-Process -FilePath $exe -ArgumentList $argLine -WindowStyle $window
}
