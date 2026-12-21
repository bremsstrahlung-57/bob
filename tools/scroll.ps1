[CmdletBinding(DefaultParameterSetName='Capture')]
param(
    [Parameter(Mandatory)][string]$Csv,
    [Parameter(Mandatory)][int]$ProcessId,
    [Parameter(Mandatory)][double]$Hz,
    [string]$SwapChain,
    [Parameter(Mandatory,ParameterSetName='Capture')][string]$PresentMon,
    [Parameter(Mandatory,ParameterSetName='Read')][switch]$ReadOnly
)
$ErrorActionPreference='Stop'
if ($Hz -le 1) {throw 'Specify the measured refresh rate'}
if (!$ReadOnly) {
    if (Test-Path -LiteralPath $Csv) {throw 'Use a new capture path'}
    if (!('ScrollProbe' -as [type])) {
        Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class ScrollProbe {
    [StructLayout(LayoutKind.Sequential)] struct Point {public int x,y;}
    [DllImport("user32")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr w,out int pid);
    [DllImport("user32")] static extern bool GetCursorPos(out Point pt);
    [DllImport("user32")] static extern IntPtr WindowFromPoint(Point pt);
    [DllImport("user32")] static extern bool PostMessage(IntPtr w,uint msg,IntPtr wp,IntPtr lp);
    public static void Wheel(int pid) {
        GetWindowThreadProcessId(GetForegroundWindow(),out int foreground);
        if (!GetCursorPos(out Point p)) throw new Exception("No pointer");
        var w=WindowFromPoint(p);
        GetWindowThreadProcessId(w,out int target);
        if (foreground!=pid || target!=pid) throw new Exception("Keep the target list focused and under the pointer");
        if(!PostMessage(w,0x20a,(IntPtr)(-120 << 16),(IntPtr)((p.y<<16)|(p.x&65535))))
            throw new Exception("Wheel dispatch failed");
    }
}
"@
    }
    Write-Host 'Focus the file list at its first row and put the pointer over it within five seconds.'
    Start-Sleep -Seconds 5
    [ScrollProbe]::Wheel($ProcessId)
    $argsList=@('--process_id',$ProcessId,'--delay',2,'--timed',8,'--terminate_after_timed','--output_file',('"'+$Csv+'"'))
    $capture=Start-Process -WindowStyle Hidden -FilePath $PresentMon -ArgumentList $argsList -PassThru
    $clock=[Diagnostics.Stopwatch]::StartNew()
    while (!$capture.HasExited) {
        if ($clock.Elapsed.TotalSeconds -gt 20) {throw 'PresentMon did not finish'}
        [ScrollProbe]::Wheel($ProcessId)
        Start-Sleep -Milliseconds 15
    }
    if ($capture.ExitCode) {throw "PresentMon failed with exit code $($capture.ExitCode)"}
}
$frames=@(Import-Csv -LiteralPath $Csv | Where-Object {
    $_.ProcessID -eq $ProcessId -and (!$SwapChain -or $_.SwapChainAddress -eq $SwapChain)
})
if (!$frames.Count -or !$frames[0].SwapChainAddress -or !$frames[0].PSObject.Properties['DisplayedTime']) {
    throw 'No PresentMon display metrics for this process'
}
if (@($frames | Group-Object SwapChainAddress).Count -ne 1) {throw 'Select the file list swap chain with -SwapChain'}
$times=@($frames | Where-Object DisplayedTime -ne 'NA' | ForEach-Object {
    [double]::Parse($_.DisplayedTime,[cultureinfo]::InvariantCulture)
} | Sort-Object)
if ($times.Count -lt 4 -or $times[0] -le 0) {throw 'Not enough valid displayed frames'}
$q=foreach ($p in 0.25,0.5,0.75) {
    $i=($times.Count-1)*$p
    $a=[math]::Floor($i)
    $times[$a]+($i-$a)*($times[[math]::Ceiling($i)]-$times[$a])
}
[pscustomobject]@{
    displayed=$times.Count; dropped=$frames.Count-$times.Count
    medianMs=$q[1]; iqrMs=$q[2]-$q[0]; maxMs=$times[-1]
    overBudget=@($times | Where-Object {$_ -gt 1000/$Hz}).Count
}
