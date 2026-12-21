param(
    [Parameter(Mandatory)][string]$Vhdx,
    [Parameter(Mandatory)][string]$Root,
    [string]$Bench = "$PSScriptRoot/../target/release/bob-bench.exe",
    [int]$Runs=30,
    [int[]]$Sizes=@(1,10,100,1000,10000,100000,1000000),
    [switch]$Hosted
)
$ErrorActionPreference='Stop'
if ($Runs -lt 30) {throw 'Need at least 30 runs'}
$Vhdx=(Resolve-Path -LiteralPath $Vhdx).Path
$Root=(Resolve-Path -LiteralPath $Root).Path
function Assert-FixtureVolume {
    $drive=(Get-Item -LiteralPath $Root).PSDrive.Name
    $disk=(Get-Partition -DriveLetter $drive).DiskNumber
    $image=Get-DiskImage -ImagePath $Vhdx
    if (!$image.Attached -or ($image | Get-Disk).Number -ne $disk) {throw 'Wrong fixture volume'}
    if (!$Hosted -and $Root -notin (Get-MpPreference).ExclusionPath) {throw 'Missing fixture exclusion'}
}
Assert-FixtureVolume
if (Test-Path engine-raw.csv) {throw "Use a fresh output directory"}
$results=foreach ($size in $Sizes) {
    $folder=Join-Path $Root "flat-$size"
    foreach ($cache in 'cold','warm') {
        for ($run=0;$run -lt $Runs;$run++) {
            $order=@('std','win32')
            if ($run%2) {[array]::Reverse($order)}
            foreach ($app in $order) {
                if ($cache -eq 'cold') {
                    Dismount-DiskImage -ImagePath $Vhdx
                    Mount-DiskImage -ImagePath $Vhdx | Out-Null
                    Assert-FixtureVolume
                } else {
                    $null=& $Bench sample $folder $size $app
                    if ($LASTEXITCODE) {throw 'Prime failed'}
                }
                $line=& $Bench sample $folder $size $app
                if ($LASTEXITCODE) {throw 'Sample failed'}
                $row=[ordered]@{cache=$cache;run=$run}
                foreach ($pair in $line.Split(' ')) {
                    $key,$value=$pair.Split('=')
                    $row[$key]=$value
                }
                [pscustomobject]$row | Export-Csv -NoTypeInformation -Append -Path engine-raw.csv
                [pscustomobject]$row
            }
        }
    }
}

$results | Group-Object count,cache,backend | ForEach-Object {
    $group=$_
    foreach ($metric in 'enumerate_ns','allocate_ns','sort_ns','total_ns','filter_ns','before_B','packed_B','with_indexes_B'){
        $sorted=@($group.Group | ForEach-Object {[long]$_.$metric} | Sort-Object)
        $quartiles=foreach($q in 0.25,0.5,0.75){
            $i=($sorted.Count-1)*$q
            $lo=[math]::Floor($i)
            $sorted[$lo]+($i-$lo)*($sorted[[math]::Ceiling($i)]-$sorted[$lo])
        }
        [pscustomobject]@{group=$group.Name;metric=$metric;q1=$quartiles[0];median=$quartiles[1];q3=$quartiles[2];iqr=$quartiles[2]-$quartiles[0]}
    }
}
