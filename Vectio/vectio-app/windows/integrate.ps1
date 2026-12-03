<#
.SYNOPSIS
  Vectio 설치 파일(NSIS)이 부르는 Windows 연동 스크립트.

.DESCRIPTION
  설치할 때(-Uninstall 없음):
    - 설치 폴더를 사용자 PATH에 추가한다. 함께 설치된 vectio.exe(CLI)를 터미널에서 바로 쓸 수 있다.
    - 탐색기 우클릭 > 보내기에 "Vectio로 공유"를 만든다. 앱을 --share로 실행해 창 없이 올린다.
  지울 때(-Uninstall): 위 둘을 되돌린다.
  허브 주소는 앱에서 한 번 입력하면 앱·CLI·보내기가 함께 쓴다(CLI는 VECTIO_URL이 있으면 그것을 우선한다).
  여러 번 실행해도 결과가 같다.

.EXAMPLE
  .\integrate.ps1 -InstallDir "$env:LOCALAPPDATA\Vectio" -AppExe "$env:LOCALAPPDATA\Vectio\vectio-app.exe"
  .\integrate.ps1 -InstallDir "$env:LOCALAPPDATA\Vectio" -Uninstall
#>
[CmdletBinding()]
param(
    # 설치 폴더(vectio.exe가 있는 곳)
    [Parameter(Mandatory = $true)]
    [string]$InstallDir,
    # 앱 실행 파일. 생략하면 설치 폴더의 vectio-app.exe
    [string]$AppExe,
    # 연동을 지운다
    [switch]$Uninstall
)

$ErrorActionPreference = 'Stop'
$InstallDir = $InstallDir.TrimEnd('\')
if (-not $AppExe) {
    $AppExe = Join-Path $InstallDir 'vectio-app.exe'
}

# 사용자 PATH. %VAR%가 든 항목이 풀려 저장되지 않도록 원래 값과 종류(REG_EXPAND_SZ)를 그대로 다룬다
function Update-UserPath {
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    try {
        $raw = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        $kind = [Microsoft.Win32.RegistryValueKind]::ExpandString
        if ($key.GetValueNames() -contains 'Path') {
            $kind = $key.GetValueKind('Path')
        }
        # 같은 폴더(대소문자·끝의 \ 무시)를 빼고, 설치할 때만 맨 뒤에 다시 붙인다
        $parts = @($raw -split ';' | Where-Object { $_ -and ($_.TrimEnd('\') -ne $InstallDir) })
        if (-not $Uninstall) {
            $parts += $InstallDir
        }
        $new = $parts -join ';'
        if ($new -ne $raw) {
            if ($new) {
                $key.SetValue('Path', $new, $kind)
            } else {
                $key.DeleteValue('Path', $false)
            }
        }
    } finally {
        $key.Close()
    }
}

function Update-SendTo {
    $link = Join-Path ([Environment]::GetFolderPath('SendTo')) 'Vectio로 공유.lnk'
    if ($Uninstall) {
        if (Test-Path -LiteralPath $link) {
            Remove-Item -LiteralPath $link
        }
        return
    }
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut($link)
    $shortcut.TargetPath = $AppExe
    # 앱은 명시적인 --share가 있어야 창 없이 올린다. 보내기가 선택한 파일 경로가 이 뒤에 붙는다
    $shortcut.Arguments = '--share'
    $shortcut.WorkingDirectory = $InstallDir
    $shortcut.IconLocation = "$AppExe,0"
    $shortcut.Description = 'Vectio 허브로 파일을 올린다'
    $shortcut.Save()
}

# 하나가 실패해도 다른 하나는 진행하고, 실패는 종료 코드로 알린다
$failed = $false
foreach ($step in 'Update-UserPath', 'Update-SendTo') {
    try {
        & $step
    } catch {
        Write-Warning "$step 실패: $_"
        $failed = $true
    }
}
if ($failed) {
    exit 1
}
