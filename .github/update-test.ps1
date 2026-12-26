# Installs the program, puts a waiting update next to it the way the updater does, and starts it.
# The program has to run the installer without windows and then come back on its own.
$ErrorActionPreference = 'Stop'
$setup = (Get-ChildItem src-tauri/target/release/bundle/nsis/*-setup.exe)[0].FullName
Start-Process $setup -ArgumentList '/S' -Wait
$exe = "$env:LOCALAPPDATA/MetroWave/metrowave.exe"
if (!(Test-Path $exe) -or !(Test-Path "$env:LOCALAPPDATA/MetroWave/uninstall.exe")) { throw 'Not installed where the updater expects it' }

$dir = "$env:LOCALAPPDATA/app.metrowave.desktop/updates"
New-Item -ItemType Directory -Force $dir | Out-Null
$file = Join-Path (Resolve-Path $dir) 'update-setup.exe'
Copy-Item $setup $file
$pending = @{ version = '999.0.0'; file = $file; sha256 = (Get-FileHash $file).Hash.ToLower(); tried = $false } | ConvertTo-Json
[IO.File]::WriteAllText("$dir/pending.json", $pending)

$before = (Get-Item $exe).CreationTimeUtc
$first = Start-Process $exe -PassThru
if (!$first.WaitForExit(20000)) { throw 'The program did not hand over to the installer' }
$again = $null
foreach ($i in 1..60) {
  Start-Sleep -Seconds 1
  $again = Get-Process metrowave -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $first.Id } | Select-Object -First 1
  if ($again) { break }
}
if (!$again) { throw 'The program did not start again after the update' }
Start-Sleep -Seconds 8
if ((Get-Process -Id $again.Id -ErrorAction SilentlyContinue) -eq $null) { throw 'The updated program stopped' }
if (!(Get-Content "$dir/pending.json" | ConvertFrom-Json).tried) { throw 'The update would be installed again and again' }
if ((Invoke-WebRequest http://127.0.0.1:41837/ -UseBasicParsing).StatusCode -ne 200) { throw 'The interface was not served' }
Write-Host "Updated and running again from $($again.Path)"
Stop-Process -Id $again.Id -Force
