param([Parameter(Mandatory)][string]$Executable)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Executable).Path
$mt = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\mt.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (!$mt) { throw 'Install the Windows SDK manifest tool' }
$temp = [IO.Path]::GetTempFileName()
try {
    & $mt.FullName -nologo "-inputresource:$exe;#1" "-out:$temp"
    if ($LASTEXITCODE) { throw 'Cannot extract the GPUI manifest' }
    & $mt.FullName -nologo -manifest $temp "$PSScriptRoot\..\bob.manifest" "-outputresource:$exe;#1"
    if ($LASTEXITCODE) { throw 'Cannot merge the long path setting' }
    & $mt.FullName -nologo "-inputresource:$exe;#1" "-out:$temp"
    if ($LASTEXITCODE) { throw 'Cannot verify merged manifest' }
    $xml = Get-Content -LiteralPath $temp -Raw
    foreach ($required in 'longPathAware[^>]*>true','PerMonitorV2','Microsoft.Windows.Common-Controls') {
        if ($xml -notmatch $required) { throw "Missing manifest setting $required" }
    }
} finally {
    Remove-Item -LiteralPath $temp
}
