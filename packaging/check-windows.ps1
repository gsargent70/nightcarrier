# Check the Windows zip on a clean Windows: unpack it, start NightCarrier with
# empty settings (no ROMs, no Rust), check its window opens and save a
# screenshot. Used by the release workflow.
#
#   pwsh packaging/check-windows.ps1 dist\nightcarrier-<ver>-x86_64-windows.zip [SCREENSHOT_DIR]
param(
    [Parameter(Mandatory = $true)][string]$Zip,
    [string]$Shots = "screenshots"
)
$ErrorActionPreference = "Stop"

$work = Join-Path ([IO.Path]::GetTempPath()) ("nc-check-" + [Guid]::NewGuid())
New-Item -ItemType Directory -Path $work | Out-Null
Expand-Archive -Path $Zip -DestinationPath $work
$exe = Get-ChildItem -Path $work -Recurse -Filter nightcarrier.exe | Select-Object -First 1
if (-not $exe) { throw "no nightcarrier.exe in $Zip" }

# Empty settings: NightCarrier keeps them in %APPDATA%\NightCarrier.
$env:APPDATA = Join-Path $work "appdata"
New-Item -ItemType Directory -Path $env:APPDATA | Out-Null
New-Item -ItemType Directory -Force -Path $Shots | Out-Null

$log = Join-Path $work "stderr.log"
$p = Start-Process -FilePath $exe.FullName -PassThru -RedirectStandardError $log
$ok = $false
for ($i = 0; $i -lt 30; $i++) {
    Start-Sleep -Seconds 1
    $p.Refresh()
    if ($p.HasExited) { break }
    if ($p.MainWindowTitle -eq "NightCarrier") { $ok = $true; break }
}
Start-Sleep -Seconds 3 # let it draw

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$bmp = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
$bmp.Save((Join-Path $Shots "nightcarrier-windows.png"), [System.Drawing.Imaging.ImageFormat]::Png)

if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
if (-not $ok) {
    Write-Error ("NightCarrier's window didn't appear (exit code: " + $p.ExitCode + "). Its output:`n" + (Get-Content -Raw -ErrorAction SilentlyContinue $log))
}
$settings = Join-Path $env:APPDATA "NightCarrier"
Write-Host "OK: $($exe.Name) started and opened its window (screenshot in $Shots)."
Write-Host "Settings folder: $settings (exists: $(Test-Path $settings))"
