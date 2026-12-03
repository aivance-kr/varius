<#
.SYNOPSIS
  Windows: 데스크톱 앱(CLI 포함) 설치 파일을 빌드하고 실행한다.

.DESCRIPTION
  1. CLI(vectio.exe)를 릴리스 빌드해 앱에 넣을 위치(vectio-app\binaries\)에 복사한다.
  2. Tauri로 NSIS 설치 파일을 만든다.
  3. 실행 중인 앱을 끝내고 설치 파일을 실행한다. 설치 파일이 앱·CLI를 설치하고,
     설치 폴더를 사용자 PATH에 넣고, 탐색기 보내기 > "Vectio로 공유"를 만든다.
  필요: Rust(MSVC), Visual Studio Build Tools. tauri-cli가 없으면 설치한다.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File deploy\build-desktop.ps1
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'

function Invoke-Checked {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$Exe $($Arguments -join ' ') 실패 (종료 코드 $LASTEXITCODE)"
    }
}

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'Rust(cargo)를 찾지 못했습니다. SETUP.md 5절로 Rust를 먼저 설치하세요.'
}

$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if (-not (Get-Command cargo-tauri -ErrorAction SilentlyContinue)) {
    Write-Host '==> tauri-cli 설치(처음 한 번)'
    Invoke-Checked cargo @('install', 'tauri-cli', '--version', '^2', '--locked')
}

$hostLine = rustc -vV | Where-Object { $_ -like 'host: *' }
if (-not $hostLine) {
    throw 'rustc 대상(host)을 읽지 못했습니다.'
}
$triple = $hostLine.Substring('host: '.Length).Trim()

Write-Host '==> CLI 빌드'
Invoke-Checked cargo @('build', '--release', '--locked', '-p', 'vectio-cli')
New-Item -ItemType Directory -Force -Path 'vectio-app\binaries' | Out-Null
Copy-Item -Force 'target\release\vectio.exe' "vectio-app\binaries\vectio-$triple.exe"

Write-Host '==> 설치 파일 빌드'
Push-Location 'vectio-app'
try {
    Invoke-Checked cargo @('tauri', 'build', '--bundles', 'nsis', '--config', 'tauri.bundle.conf.json')
} finally {
    Pop-Location
}

$setup = Get-ChildItem 'target\release\bundle\nsis\*-setup.exe' |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1
if (-not $setup) {
    throw '설치 파일을 찾지 못했습니다: target\release\bundle\nsis\'
}

Write-Host "==> 설치: $($setup.FullName)"
Get-Process -Name 'vectio-app' -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Process -FilePath $setup.FullName -Wait

Write-Host '설치했습니다. 시작 메뉴에서 Vectio를 실행해 허브 주소를 입력하세요.'
Write-Host '그 주소를 CLI(vectio)와 탐색기 보내기 > Vectio로 공유도 씁니다. CLI는 새 PowerShell 창에서 vectio list로 확인하세요.'
