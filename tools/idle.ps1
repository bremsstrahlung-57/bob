param(
    [Parameter(Mandatory)][string]$Bob,
    [Parameter(Mandatory)][string]$Folder
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
$Folder = (Resolve-Path -LiteralPath $Folder).Path
if (!(Split-Path $Folder -Leaf).StartsWith('flat-') -or
    !(Split-Path (Split-Path $Folder) -Leaf).StartsWith('bob-bench-')) {
    throw 'Expected a bob-bench folder'
}
$app = Start-Process -FilePath $Bob -ArgumentList ('"'+$Folder+'"') -PassThru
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
    $cpu = $app.TotalProcessorTime
    $timer = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds 30
    $app.Refresh()
    if ($app.HasExited) { throw 'Bob exited during sampling' }
    $delta = $app.TotalProcessorTime - $cpu
    $timer.Stop()
    Write-Output "elapsed_ms=$($timer.Elapsed.TotalMilliseconds) process_cpu_ms=$($delta.TotalMilliseconds)"
} finally {
    if (!$app.HasExited) { $null = $app.CloseMainWindow() }
}
