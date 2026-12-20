param(
    [Parameter(Mandatory)][string]$Folder,
    [Parameter(Mandatory)][string]$FilePilot,
    [Parameter(Mandatory)][string]$Bob,
    [int]$Samples = 100,
    [Parameter(Mandatory)][string]$NullApp,
    [Parameter(Mandatory)][scriptblock]$Prepare,
    [switch]$Reverse,
    [switch]$Warm
)
$ErrorActionPreference = 'Stop'
$Folder = (Resolve-Path -LiteralPath $Folder).Path
if (!(Split-Path $Folder -Leaf).StartsWith('flat-') -or
    !(Split-Path (Split-Path $Folder) -Leaf).StartsWith('bob-bench-')) {
    throw 'Expected a bob-bench folder'
}

Add-Type -Path "$PSScriptRoot/SelectionProbe.cs"
$shell = New-Object -ComObject Shell.Application
$failed = $false
$programs = @($NullApp, "explorer.exe", $FilePilot, $Bob)
if ($Reverse) { [array]::Reverse($programs) }
foreach ($program in $programs) {
    foreach ($pass in 0..([int]$Warm.IsPresent)) {
        & $Prepare $program $Folder
        $explorer = $program -eq 'explorer.exe'
        $window = [IntPtr]::Zero
        $before = @($shell.Windows() | ForEach-Object { $_.HWND })
        $timer = [Diagnostics.Stopwatch]::StartNew()
        $app = Start-Process -FilePath $program -ArgumentList ('"'+$Folder+'"') -PassThru
        try {
            while ($window -eq [IntPtr]::Zero -and $timer.Elapsed.TotalSeconds -lt 30) {
                if ($explorer) {
                    foreach ($item in $shell.Windows()) {
                        if ($item.HWND -notin $before -and $item.Document.Folder.Self.Path -eq $Folder) {
                            $window = [IntPtr]$item.HWND
                            break
                        }
                    }
                } else {
                    $app.Refresh()
                    if ($app.HasExited) { throw 'Process exited before measurement' }
                    $window = $app.MainWindowHandle
                }
                if ($window -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 10 }
            }
            if ($window -eq [IntPtr]::Zero) { throw 'No new fixture window' }
            Write-Verbose "$program window detected after $($timer.Elapsed.TotalMilliseconds) ms"
            Start-Sleep -Seconds 4
            if ($explorer) {
                Add-Type -AssemblyName UIAutomationClient
                $root = [System.Windows.Automation.AutomationElement]::FromHandle($window)
                $list = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants,
                    [System.Windows.Automation.PropertyCondition]::new(
                        [System.Windows.Automation.AutomationElement]::AutomationIdProperty, 'listview'))
                if (!$list) { throw 'Explorer file list missing' }
                $list.SetFocus()
            }
            if ($program -eq $FilePilot -and !$app.MainWindowTitle.Contains((Split-Path $Folder -Leaf))) {
                throw 'File Pilot did not show the fixture'
            }
            $times=[SelectionProbe]::Measure($window, $Samples)
            if ($Warm -and !$pass) {continue}
            $ordered=@($times | Sort-Object)
            [pscustomobject]@{
                Program=$program
                Median=$ordered[[Math]::Floor(($Samples-1)/2)]
                P99=$ordered[[Math]::Ceiling(0.99*$Samples)-1]
                Raw=$times -join " "
            }
        } catch {
            $failed = $true
            Write-Warning "$program failed: $_"
        } finally {
            if ($window -ne [IntPtr]::Zero) {
                if ($explorer) {
                    foreach ($item in $shell.Windows()) {
                        if ($item.HWND -eq $window -and $item.Document.Folder.Self.Path -eq $Folder) {
                            $item.Quit()
                        }
                    }
                } elseif (!$app.HasExited) {
                    $null = $app.CloseMainWindow()
                    if (!$app.WaitForExit(10000)){throw "Window did not close"}
                }
            }
        }
    }
}
if ($failed) { throw "Incomplete selection block" }
