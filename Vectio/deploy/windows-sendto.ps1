<#
.SYNOPSIS
  탐색기 우클릭 > 보내기에 "Vectio로 공유"를 등록한다.

.DESCRIPTION
  vectio.exe를 가리키는 바로가기를 SendTo 폴더에 만든다. 파일을 골라 보내기를 누르면
  vectio가 화면 없이 파일을 올리고 Windows 알림으로 결과를 알린다.
  -Url을 주면 사용자 환경변수 VECTIO_URL로 저장한다(탐색기가 실행하는 프로그램은
  터미널의 환경변수를 받지 못하므로 사용자 환경변수여야 한다).

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\windows-sendto.ps1 -Url http://martin-server:18080
  powershell -ExecutionPolicy Bypass -File .\windows-sendto.ps1 -Exe C:\Tools\vectio.exe
  powershell -ExecutionPolicy Bypass -File .\windows-sendto.ps1 -Uninstall
#>
[CmdletBinding()]
param(
    # vectio.exe 경로. 생략하면 PATH에서 찾는다
    [string]$Exe,
    # 허브 주소. 생략하면 이미 설정된 VECTIO_URL을 그대로 쓴다
    [string]$Url,
    # 바로가기를 지운다
    [switch]$Uninstall
)

$ErrorActionPreference = 'Stop'
$linkName = 'Vectio로 공유.lnk'
$sendTo = [Environment]::GetFolderPath('SendTo')
$link = Join-Path $sendTo $linkName

if ($Uninstall) {
    if (Test-Path -LiteralPath $link) {
        Remove-Item -LiteralPath $link
        Write-Host "삭제했습니다: $link"
    } else {
        Write-Host "등록되어 있지 않습니다: $link"
    }
    return
}

if (-not $Exe) {
    $found = Get-Command vectio.exe -ErrorAction SilentlyContinue
    if (-not $found) {
        throw 'vectio.exe를 PATH에서 찾지 못했습니다. -Exe <경로>로 지정하세요.'
    }
    $Exe = $found.Source
}
$Exe = (Resolve-Path -LiteralPath $Exe).Path

if ($Url) {
    $uri = $null
    if (-not [Uri]::TryCreate($Url, [UriKind]::Absolute, [ref]$uri) -or $uri.Scheme -notin 'http', 'https') {
        throw "허브 주소가 올바르지 않습니다: $Url (예: http://martin-server:18080)"
    }
    [Environment]::SetEnvironmentVariable('VECTIO_URL', $Url, 'User')
    Write-Host "사용자 환경변수 VECTIO_URL을 설정했습니다: $Url"
} elseif (-not [Environment]::GetEnvironmentVariable('VECTIO_URL', 'User')) {
    Write-Warning '사용자 환경변수 VECTIO_URL이 없습니다. -Url <허브 주소>로 다시 실행하세요.'
}

$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($link)
$shortcut.TargetPath = $Exe
# 보내기가 선택한 파일 경로를 뒤에 붙여 실행한다. 창은 최소화로 띄운다(7)
$shortcut.WindowStyle = 7
$shortcut.Description = 'Vectio 허브로 파일을 올린다'
$shortcut.Save()

Write-Host "등록했습니다: $link"
Write-Host '탐색기에서 파일 우클릭 > 보내기 > Vectio로 공유 를 사용하세요. (새 환경변수는 탐색기를 다시 시작해야 적용될 수 있습니다)'
