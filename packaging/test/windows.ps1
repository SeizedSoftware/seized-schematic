# Installs a Windows setup unattended, shows that the installed programs work, and removes it
# again (ADR-0226; ECA-014, SYS-014, SYS-015).
#
#   packaging\test\windows.ps1 -Setup <setup.exe>
#
# Needs an administrator, for the service.
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'
# Not in the user's temporary folder: the service runs as an account that cannot read it.
$work = "$env:SystemDrive\seized-schematic-test"
New-Item -ItemType Directory $work | Out-Null

# Runs a program that has to end by itself: a setup that asks something would wait for ever.
function Invoke-Within([int]$Seconds, [string]$Program, [string[]]$Arguments) {
    $p = Start-Process $Program $Arguments -PassThru
    # Read now: without it Windows PowerShell forgets the exit code.
    $null = $p.Handle
    if (-not $p.WaitForExit($Seconds * 1000)) {
        $p.Kill()
        throw "$Program did not end within $Seconds s"
    }
    if ($p.ExitCode -ne 0) { throw "$Program ended with $($p.ExitCode)" }
}

function Wait-For([int]$Seconds, [string]$What, [scriptblock]$Test) {
    foreach ($n in 1..$Seconds) {
        if (& $Test) { return }
        Start-Sleep 1
    }
    throw "$What did not happen within $Seconds s"
}

# A failed check does not hide the ones after it: a run costs too much to find one at a time.
$script:failed = @()
function Assert([bool]$Ok, [string]$What) {
    if (-not $Ok) {
        Write-Host "FAILED: $What"
        $script:failed += $What
    }
}
function Step([string]$Name, [scriptblock]$Body) {
    Write-Host "== $Name"
    try { . $Body } catch { Assert $false "${Name}: $_" }
}

function Get-Installed([string]$Folder) {
    Get-ChildItem $Folder -Recurse -File |
        # The uninstaller's log and the demo model hold the time they were made.
        ForEach-Object {
            $same = if ($_.Name -like 'unins*' -or $_.Name -eq 'demo.sscm') { '' } else { (Get-FileHash $_.FullName).Hash }
            "$($_.FullName.Substring($Folder.Length)) $same"
        }
}

function Remove-Installed([string]$Folder) {
    Invoke-Within 120 "$Folder\unins000.exe" '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'
    # The uninstaller goes on in a copy of itself.
    Wait-For 60 'Removing the program folder' { -not (Test-Path $Folder) }
}

$app = "$work\app"
$silent = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/ALLUSERS'

Step 'Unattended installation, saving the answers (ECA-014)' {
    Invoke-Within 300 $Setup ($silent + "/DIR=$app", '/TYPE=shared', '/TASKS=associate,demo', '/PROGRAMLANG=de',
        "/PROJECTS=$work\projects", "/SAVEINF=$work\answers.inf", "/LOG=$work\first.log")
    Get-Content "$work\answers.inf"
    $script:first = Get-Installed $app
    Assert (Test-Path "$app\seized-schematic.ini") 'the shared variant brings its startup file'
    Assert (Test-Path "$app\demo\demo.sscm") 'the demo model is installed'
    $defaults = Get-Content "$app\seized-schematic.defaults.toml" -Raw
    Assert ($defaults -match 'de' -and $defaults -match 'projects') 'the given defaults are written'
    Remove-Installed $app
}

Step 'The same installation from the saved answers' {
    Invoke-Within 300 $Setup ($silent + "/LOADINF=$work\answers.inf", "/LOG=$work\second.log")
    $second = Get-Installed $app
    $difference = Compare-Object $first $second
    $difference | Out-String | Write-Host
    Assert (-not $difference) 'the saved answers repeat the installation'
    $command = (Get-ItemProperty "HKLM:\Software\Classes\$((Get-ItemProperty 'HKLM:\Software\Classes\.ssch').'(default)')\shell\open\command").'(default)'
    Assert ($command -eq "`"$app\seized-schematic.exe`" `"%1`"") 'project files open with the program'
}

Step 'The window opens a sample project' {
    # The shared variant's folders come from the user's; the console shows the self-check.
    $check = & "$app\seized-schematic.exe" --self-check | Out-String
    Write-Host $check
    $script:project = & "$app\seized-schematic-cli.exe" new $work Sample
    Assert (Test-Path $project) 'the command-line tool makes a project'
    # Opened as Explorer does it.
    Start-Process $project
    Wait-For 120 'Opening the project' { Test-Path "$work\Sample.sschdata\users\*" }
    Start-Sleep 5
    $window = Get-Process seized-schematic
    Assert ($window.MainWindowHandle -ne 0) 'the window is there'
    Stop-Process $window
}

Step 'The server runs as a service' {
    $data = "$work\data"
    & "$app\seized-server.exe" init --data $data --org Sample --admin admin@example.com | Out-Null
    & "$app\seized-server.exe" service install --name seized-server-test --data $data --addr 127.0.0.1:8659
    Assert ($LASTEXITCODE -eq 0) 'the service is installed'
    $answers = { try { (Invoke-WebRequest http://127.0.0.1:8659/viewer -UseBasicParsing).StatusCode -eq 200 } catch { $false } }
    Wait-For 30 'An answer of the service' $answers
    # A browser client, as SYS-015 asks: the page's own script has run when it shows the sign-in.
    $edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
    $page = & $edge --headless --disable-gpu "--user-data-dir=$work\edge" --dump-dom http://127.0.0.1:8659/viewer/ | Out-String
    Assert ($page -match '<dialog id="login" open') 'the browser shows the viewer'
    & "$app\seized-server.exe" service uninstall --name seized-server-test
    Assert ($LASTEXITCODE -eq 0) 'the service is removed'
    Assert (-not (& $answers)) 'the service has stopped'
}

Step 'Uninstallation' {
    Remove-Installed $app
    Assert (-not (Test-Path 'HKLM:\Software\Classes\SeizedSchematic.Project.*')) 'the file association is gone'
    Assert (Test-Path $project) 'projects stay'
}

if ($script:failed) {
    Get-ChildItem $work -Filter *.log | ForEach-Object {
        Write-Host "--- $($_.Name)"
        Get-Content $_.FullName -Tail 40
    }
    Get-Content "$work\data\*.log" -ErrorAction SilentlyContinue
    throw "$($script:failed.Count) check(s) failed: $($script:failed -join '; ')"
}
Write-Host '== OK'
