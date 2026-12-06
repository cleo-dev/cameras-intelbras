# Baixa o FFmpeg LGPL shared (headers + .lib + DLLs) para third_party/ffmpeg.
# A versão precisa casar com a do crate ffmpeg-next (9.x -> FFmpeg 9.0).
$ErrorActionPreference = 'Stop'
$Version = '9.0'
$Name = "ffmpeg-n$Version-latest-win64-lgpl-shared-$Version"
$Url = "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/latest/$Name.zip"
$Root = Split-Path -Parent $PSScriptRoot
$ThirdParty = Join-Path $Root 'third_party'
$Dest = Join-Path $ThirdParty 'ffmpeg'
$Tmp = Join-Path $ThirdParty '_download'

if (Test-Path (Join-Path $Dest 'include\libavcodec\avcodec.h')) {
    Write-Host "FFmpeg já está em $Dest"
    exit 0
}
if (Test-Path $Tmp) { Remove-Item -Recurse -Force $Tmp }
New-Item -ItemType Directory -Force $Tmp | Out-Null
$Zip = Join-Path $Tmp "$Name.zip"
Write-Host "Baixando $Url"
Invoke-WebRequest -Uri $Url -OutFile $Zip
Expand-Archive -Path $Zip -DestinationPath $Tmp
$Inner = Get-ChildItem $Tmp -Directory | Select-Object -First 1
if (-not $Inner) { throw "Arquivo zip sem a pasta esperada" }
if (Test-Path $Dest) { Remove-Item -Recurse -Force $Dest }
Move-Item $Inner.FullName $Dest
Remove-Item -Recurse -Force $Tmp
Write-Host "FFmpeg instalado em $Dest"
