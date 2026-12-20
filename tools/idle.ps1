param(
    [Parameter(Mandatory)][string]$Bob,
    [Parameter(Mandatory)][string]$Folder,
    [ValidateSet("focused","minimized","occluded")][string]$State="focused"
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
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
        $pattern=$window.GetCurrentPattern([System.Windows.Automation.WindowPattern]::Pattern)
        if ($State -eq "minimized"){ $pattern.SetWindowVisualState("Minimized") }
        else { $window.SetFocus() }
    }
    Start-Sleep -Seconds 3
    $app.Refresh()
    $threads=@{}
    foreach ($thread in $app.Threads){$threads[$thread.Id]=$thread.TotalProcessorTime}
    $start=([datetime]::Now-$app.StartTime).TotalMilliseconds*1e6
    $cpu = $app.TotalProcessorTime
    $timer = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds 30
    $app.Refresh()
    if ($app.HasExited) { throw 'Bob exited during sampling' }
    $delta = $app.TotalProcessorTime - $cpu
    $timer.Stop()
    $end=$start+$timer.Elapsed.TotalMilliseconds*1e6
    foreach ($thread in $app.Threads){
        if ($threads.ContainsKey($thread.Id)){
            Write-Output "tid=$($thread.Id) cpu_ms=$(($thread.TotalProcessorTime-$threads[$thread.Id]).TotalMilliseconds)"
        }
    }
    Write-Output "elapsed_ms=$($timer.Elapsed.TotalMilliseconds) process_cpu_ms=$($delta.TotalMilliseconds)"
} finally {
    if ($cover){$cover.Dispose()}
    if (!$app.HasExited) { $null = $app.CloseMainWindow() }
    if ($app.WaitForExit(10000) -and $end){
        $events=Import-Csv $trace
        if (!$events -or $events.Count -ge 8192){throw "Missing or full trace $trace"}
        $renders=@($events | Where-Object {$_.span -eq "render" -and [double]$_.start_ns -ge $start -and [double]$_.start_ns -lt $end})
        Write-Output "state=$State renders=$($renders.Count) trace=$trace"
    }
}
