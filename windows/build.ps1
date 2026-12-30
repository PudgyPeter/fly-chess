# Builds FlyChess-Setup.exe. Needs gcc (MinGW) and NSIS, both set up by the GitHub workflow.
$ErrorActionPreference = "Stop"
function Check { if ($LASTEXITCODE -ne 0) { throw "step failed" } }
$app = "build\FlyChess"
New-Item -ItemType Directory -Force "$app\app" | Out-Null
$url = "https://github.com/astral-sh/python-build-standalone/releases/download/20241016/cpython-3.12.7%2B20241016-x86_64-pc-windows-msvc-install_only_stripped.tar.gz"
curl.exe -sSfL -o build\python.tgz $url; Check
tar -xzf build\python.tgz -C $app; Check
Rename-Item "$app\python" runtime
& "$app\runtime\python.exe" -m pip install --no-warn-script-location --no-compile numpy==2.6.0 scipy==1.18.1 chess==1.11.2; Check
Copy-Item app\app.py, app\core.py, app\index.html, app\fly.npz "$app\app"
Copy-Item windows\README.txt $app
gcc -O2 -s -municode -o "$app\FlyChess.exe" windows\launch.c; Check
makensis windows\installer.nsi; Check
