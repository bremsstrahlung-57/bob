param([Parameter(Mandatory)][string]$Root)
$ErrorActionPreference='Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted') {throw 'Requires a disposable Windows hosted runner'}
Add-Type -AssemblyName System.Windows.Forms
$shell=New-Object -ComObject Shell.Application
$probe='target/release/examples/clipboard_probe.exe'
$failed=0
foreach ($direction in 'ExplorerToBob','BobToExplorer') {
    foreach ($action in 'copy','cut') {
        try {
            $name="$direction-$action-東京.txt"
            $path=Join-Path $Root $name
            $destination=Join-Path $Root "$direction-$action"
            New-Item -ItemType Directory -Path $destination | Out-Null
            [IO.File]::WriteAllText($path,$name)
            if ($direction -eq 'ExplorerToBob') {
                $folder=$shell.NameSpace($Root)
                $selected=$folder.ParseName($name)
                if (!$selected -or $selected.Path -ne $path){throw "Explorer does not see $path"}
                $selected.InvokeVerb($action)
                $timer=[Diagnostics.Stopwatch]::StartNew()
                $nextAttempt=1500
                do {
                    [Windows.Forms.Application]::DoEvents()
                    if ($timer.ElapsedMilliseconds -ge $nextAttempt) {
                        Write-Output "Waiting for Shell $action to publish CF_HDROP"
                        $selected.InvokeVerb($action)
                        $nextAttempt+=1500
                    }
                    Start-Sleep -Milliseconds 50
                    $list=[Windows.Forms.Clipboard]::GetFileDropList()
                } while ($path -notin $list -and $timer.Elapsed.TotalSeconds -lt 5)
                if ($path -notin $list){throw "Shell did not publish the selected path in CF_HDROP"}
                Write-Output "Explorer formats $([Windows.Forms.Clipboard]::GetDataObject().GetFormats() -join ', ')"
                $reader=Start-Process -PassThru -NoNewWindow -FilePath $probe -ArgumentList @("read",$action,('"'+$path+'"'))
                while (!$reader.HasExited) {
                    [Windows.Forms.Application]::DoEvents()
                    Start-Sleep -Milliseconds 10
                }
                if ($reader.ExitCode) {throw 'Bob could not read the Explorer file list and effect'}
            } else {
                & $probe write $action $path
                if ($LASTEXITCODE) {throw 'Bob could not write the clipboard'}
                $shell.NameSpace($destination).Self.InvokeVerb('paste')
                $target=Join-Path $destination $name
                $timer=[Diagnostics.Stopwatch]::StartNew()
                while (!(Test-Path -LiteralPath $target) -and $timer.Elapsed.TotalSeconds -lt 15) {Start-Sleep -Milliseconds 200}
                Start-Sleep -Milliseconds 500
                if ([IO.File]::ReadAllText($target) -ne $name -or (Test-Path -LiteralPath $path) -ne ($action -eq 'copy')) {throw 'Explorer paste did not match the requested effect'}
            }
            Write-Output "PASS $direction $action"
        } catch {
            Write-Warning "$direction $action failed. $_"
            $failed++
        }
    }
}
if ($failed) {throw "$failed clipboard cases failed"}
