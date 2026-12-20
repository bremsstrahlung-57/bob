param(
    [Parameter(Mandatory)][string]$Bob,
    [Parameter(Mandatory)][string]$Folder,
    [ValidateSet("focused","minimized","occluded")][string]$State="focused",
    [switch]$Etw
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
if (!("IdleState" -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class IdleState {
  [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr w, int mode);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr w);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
}
"@
}
$recording=$false
$end=$null
$cover=$null
$Folder = (Resolve-Path -LiteralPath $Folder).Path
if (!(Split-Path $Folder -Leaf).StartsWith('flat-') -or
    !(Split-Path (Split-Path $Folder) -Leaf).StartsWith('bob-bench-')) {
    throw 'Expected a bob-bench folder'
}
$trace=Join-Path $env:TEMP ("bob-"+[guid]::NewGuid()+".csv")
$app = Start-Process -Environment @{BOB_TRACE="1"} -RedirectStandardError $trace -FilePath $Bob -ArgumentList ('"'+$Folder+'"') -PassThru
try {
    Start-Sleep -Seconds 10
    $app.Refresh()
    if (!$app.MainWindowHandle.ToInt64()) { throw 'No visible Bob window' }
    $window = [System.Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
    $elements = $window.FindAll([System.Windows.Automation.TreeScope]::Descendants,
        [System.Windows.Automation.Condition]::TrueCondition)
    $items = @($elements | Where-Object {
        $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::ListItem -or
        $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::DataItem
    })
    Write-Output "UI Automation descendants=$($elements.Count) list_or_data_items=$($items.Count)"
    $app.Refresh()
    Add-Type -AssemblyName System.Windows.Forms
    $cover=$null
    if ($State -eq "occluded"){
        $cover=[Windows.Forms.Form]::new()
        $cover.WindowState="Maximized"
        $cover.TopMost=$true
        $cover.Show()
        [Windows.Forms.Application]::DoEvents()
    } else {
        if ($State -eq "minimized") { $null=[IdleState]::ShowWindowAsync($app.MainWindowHandle,6) }
        else { $null=[IdleState]::SetForegroundWindow($app.MainWindowHandle) }
    }
    $handle=$app.MainWindowHandle
    if ($Etw) {
        wpr -start GeneralProfile -start Power -filemode
        $recording=$LASTEXITCODE -eq 0
        if (!$recording){Write-Warning "WPR unavailable"}
    }
    Start-Sleep -Seconds 3
    if ($State -eq "focused" -and [IdleState]::GetForegroundWindow() -ne $handle){throw "Window not focused"}
    if ($State -eq "minimized" -and ![IdleState]::IsIconic($handle)){throw "Window not minimized"}
    $app.Refresh()
    $threads=@{}
    foreach ($thread in $app.Threads){$threads[$thread.Id]=$thread.TotalProcessorTime}
    $start=([datetime]::Now-$app.StartTime).TotalMilliseconds*1e6
    $cpu = $app.TotalProcessorTime
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while ($timer.Elapsed.TotalSeconds -lt 30) {
        if ($cover){[Windows.Forms.Application]::DoEvents()}
        Start-Sleep -Milliseconds 100
    }
    $app.Refresh()
    if ($app.HasExited) { throw 'Bob exited during sampling' }
    $delta = $app.TotalProcessorTime - $cpu
    $timer.Stop()
    if ($State -eq "focused" -and [IdleState]::GetForegroundWindow() -ne $handle){throw "Focus lost"}
    if ($State -eq "minimized" -and ![IdleState]::IsIconic($handle)){throw "Minimized state lost"}
    $end=$start+$timer.Elapsed.TotalMilliseconds*1e6
    foreach ($thread in $app.Threads){
        if ($threads.ContainsKey($thread.Id)){
            Write-Output "tid=$($thread.Id) cpu_ms=$(($thread.TotalProcessorTime-$threads[$thread.Id]).TotalMilliseconds)"
        }
    }
    Write-Output "elapsed_ms=$($timer.Elapsed.TotalMilliseconds) process_cpu_ms=$($delta.TotalMilliseconds)"
} finally {
    if ($recording){wpr -stop "idle-$State.etl"}
    if ($cover){$cover.Dispose()}
    if (!$app.HasExited) { $null = $app.CloseMainWindow() }
    if (!$app.WaitForExit(10000)){throw "Bob failed to close"}
    if ($end){
        if ($Etw){Copy-Item -LiteralPath $trace -Destination "idle-$State.csv"}
        $events=Get-Content $trace | Where-Object {$_ -match "^[a-z_]+,[0-9]+,[0-9]+$"} | ConvertFrom-Csv -Header span,start_ns,duration_ns
        if (!$events -or $events.Count -ge 8192){throw "Missing or full trace $trace"}
        $renders=@($events | Where-Object {$_.span -eq "render" -and [double]$_.start_ns -ge $start -and [double]$_.start_ns -lt $end})
        Write-Output "state=$State renders=$($renders.Count) trace=$trace"
    }
}
