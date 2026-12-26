# Starts the built program, checks that the window appears and takes a picture of it.
$ErrorActionPreference = 'Stop'
$app = Start-Process src-tauri/target/release/metrowave.exe -PassThru
Start-Sleep -Seconds 25
$app.Refresh()
if ($app.HasExited) { throw "The program stopped with code $($app.ExitCode)" }
$page = Invoke-WebRequest http://127.0.0.1:41837/ -UseBasicParsing
if ($page.Content -notmatch 'js/app.js') { throw 'The interface was not served' }
Write-Host "Window: '$($app.MainWindowTitle)'"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$picture = New-Object System.Drawing.Bitmap $area.Width, $area.Height
[System.Drawing.Graphics]::FromImage($picture).CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size)
$picture.Save("$PWD/screenshot.png")
if ($app.MainWindowTitle -notmatch 'MetroWave') { throw 'The window did not open' }
Stop-Process -Id $app.Id -Force
