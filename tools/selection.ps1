param(
    [Parameter(Mandatory)][string]$Vhdx,
    [Parameter(Mandatory)][string]$Folder,
    [Parameter(Mandatory)][string]$FilePilot,
    [Parameter(Mandatory)][string]$Bob,
    [Parameter(Mandatory)][string]$NullApp,
    [Parameter(Mandatory)][double]$Hz,
    [int]$Runs=30
)
$ErrorActionPreference='Stop'
if ($Runs -lt 30 -or $Hz -le 0){throw 'Invalid run count or refresh rate'}
if (Test-Path selection-raw.csv){throw 'Use a fresh output directory'}
if ((Get-Item $FilePilot).VersionInfo.FileVersion -ne '0.8.5.0'){throw 'Check File Pilot version'}
if ($Bob -match '[\\/]debug[\\/]'){throw 'Release Bob required'}
$Vhdx=(Resolve-Path -LiteralPath $Vhdx).Path
$Folder=(Resolve-Path -LiteralPath $Folder).Path
$drive=(Get-Item -LiteralPath $Folder).PSDrive.Name
if ((Split-Path $Folder) -notin (Get-MpPreference).ExclusionPath) {throw 'Missing benchmark root exclusion'}
function Assert-Volume {
    $disk=(Get-DiskImage -ImagePath $Vhdx | Get-Disk).Number
    if ($disk -ne (Get-Partition -DriveLetter $drive).DiskNumber) {throw 'Unexpected fixture volume'}
}
Assert-Volume
if (@(Get-ChildItem -LiteralPath $Folder -File).Count -ne 10000) {throw 'Expected 10k files'}
$apps=@{Folder=$Folder;NullApp=$NullApp;Bob=$Bob;FilePilot=$FilePilot}
$prepare={
    param($Program,$Path)
    if ($cache -eq 'cold') {
        Dismount-DiskImage -ImagePath $Vhdx
        Mount-DiskImage -ImagePath $Vhdx | Out-Null
        Assert-Volume
    }
}
$rows=foreach ($cache in 'cold','warm'){
    for ($run=0;$run -lt $Runs;$run++){
        $block=@(& "$PSScriptRoot/desktop.ps1" @apps -Prepare $prepare -Warm:($cache -eq 'warm') -Reverse:($run%2 -eq 1))
        if ($block.Count -ne 4){throw 'Incomplete selection block'}
        $floor=$block | Where-Object Program -eq $NullApp
        foreach ($sample in $block){
            $row=[pscustomobject]@{
                cache=$cache;run=$run;program=$sample.Program
                median=$sample.Median;p99=$sample.P99
                deltaMedian=$sample.Median-$floor.Median
                deltaP99=$sample.P99-$floor.P99;raw=$sample.Raw
            }
            $row | Export-Csv -Path selection-raw.csv -Append -NoTypeInformation
            $row
        }
    }
}
foreach ($group in ($rows | Group-Object cache,program)){
    foreach ($metric in 'median','p99','deltaMedian','deltaP99'){
        $v=@($group.Group | ForEach-Object {$_.$metric} | Sort-Object)
        $q=foreach ($p in 0.25,0.5,0.75){
            $x=$p*($v.Count-1)
            $lo=[math]::Floor($x)
            $v[$lo]+($x-$lo)*($v[[math]::Ceiling($x)]-$v[$lo])
        }
        [pscustomobject]@{group=$group.Name;metric=$metric;median=$q[1];q1=$q[0];q3=$q[2];iqr=$q[2]-$q[0];refreshMs=1000/$Hz}
    }
}
