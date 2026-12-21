# Only run on a disposable hosted runner. Never attach an existing disk.
param([switch]$ShellOnly,[switch]$TransfersOnly,[switch]$SmallOnly,[switch]$Selection)
$ErrorActionPreference='Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') {
    throw 'Requires a disposable Windows hosted runner'
}
$disk=Join-Path $env:RUNNER_TEMP ("bob-"+[guid]::NewGuid()+".vhdx")
if ((Test-Path -LiteralPath $disk) -or (Get-PSDrive S -ErrorAction SilentlyContinue)) {throw 'Scratch location occupied'}
@"
create vdisk file="$disk" maximum=8192 type=expandable
select vdisk file="$disk"
attach vdisk
"@ | diskpart.exe
$image=Get-DiskImage -ImagePath $disk
if (!$image.Attached) {throw 'Could not attach scratch disk'}
$volume=$image | Get-Disk
if ($volume.PartitionStyle -ne 'RAW' -or $volume.Size -ne 8GB) {throw 'Expected a blank 8 GiB disk'}
$partition=$volume | Initialize-Disk -PartitionStyle GPT -PassThru | New-Partition -UseMaximumSize -DriveLetter S
$partition | Format-Volume -FileSystem NTFS -NewFileSystemLabel BobScratch -Confirm:$false
$root='S:\bob-bench-fixtures'
$added=$false
try {
    if ($ShellOnly) {& "$PSScriptRoot/shell-tests.ps1" -Root 'S:\'; return}
    $env:BOB_SCRATCH='S:\'
    cargo test --locked --release -p bob-jobs -- --exact crash::cross_volume --ignored --nocapture
    $crossFailed=$LASTEXITCODE
    if ($crossFailed) {Write-Warning "Cross-volume test failed. Continuing independent engine measurements."}
    if ($TransfersOnly){
        cargo test --locked --release -p bob-jobs -- --exact crash::explorer_restore --ignored --nocapture
        if ($LASTEXITCODE -or $crossFailed){throw "Transfer test failed"}
        return
    }
    $defender=if (Get-Command Get-MpComputerStatus -ErrorAction SilentlyContinue) {Get-MpComputerStatus -ErrorAction SilentlyContinue}
    if ($defender.AntivirusEnabled) {
        if ($root -notin (Get-MpPreference).ExclusionPath) {
            Add-MpPreference -ExclusionPath $root
            $added=$true
        }
        if ($root -notin (Get-MpPreference).ExclusionPath) {throw 'Exclusion not active'}
        Write-Output "Verified Defender exclusion $root"
    } else {
        Write-Output 'Diagnostic only. Defender is absent or disabled on this runner.'
    }
    $sizes=1,10,100,1000,10000,100000,1000000
    if ($SmallOnly){$sizes=1,10,100}
    if ($Selection){$sizes=10000}
    & target/release/bob-bench.exe prepare $root $sizes[-1]
    if ($LASTEXITCODE) {throw 'Could not prepare fixtures'}
    if ($Selection){
        $hz=(Get-CimInstance Win32_VideoController | Where-Object CurrentRefreshRate -gt 1 | Select-Object -First 1).CurrentRefreshRate
        if (!$hz){throw "No display with a measurable refresh rate"}
        & "$PSScriptRoot/selection.ps1" -Vhdx $disk -Folder "$root\flat-10000" -Bob (Resolve-Path target/release/bob.exe).Path -FilePilot (Resolve-Path target/FPilot.exe).Path -NullApp (Resolve-Path target/release/null.exe).Path -Hz $hz | Format-Table -AutoSize
        return
    }
    & "$PSScriptRoot/engine.ps1" -Root $root -Vhdx $disk -Sizes $sizes -Hosted | Format-Table -AutoSize
    if ($crossFailed) {throw "Cross-volume test failed"}
} finally {
    if ($added) {Remove-MpPreference -ExclusionPath $root}
    if ((Get-DiskImage -ImagePath $disk).Attached) {Dismount-DiskImage -ImagePath $disk}
}
