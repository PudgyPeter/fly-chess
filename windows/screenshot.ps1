# Opens the installed app and photographs the screen, to prove the window draws on Windows.
$app = Start-Process "$env:LOCALAPPDATA\FlyChess\flychess.exe" -PassThru
Start-Sleep -Seconds 25
if ($app.HasExited) { throw "the app closed by itself (code $($app.ExitCode))" }
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$picture = New-Object System.Drawing.Bitmap $area.Width, $area.Height
[System.Drawing.Graphics]::FromImage($picture).CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size)
$picture.Save("$PWD\screenshot.png")
Stop-Process -Id $app.Id -Force
