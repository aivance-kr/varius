#!/bin/sh
# Finder 우클릭 > 빠른 동작 > "Vectio로 공유"를 등록한다(Automator 없이 워크플로 파일을 직접 만든다).
#
#   deploy/macos-quick-action.sh --url http://martin-server:18080   CLI(vectio)로 연결, 허브 주소 저장
#   deploy/macos-quick-action.sh                                    CLI로 연결, 저장된 주소 또는 VECTIO_URL 사용
#   deploy/macos-quick-action.sh --app                              데스크톱 앱(Vectio.app --share)으로 연결
#   deploy/macos-quick-action.sh --uninstall                        등록 해제
#
# 만드는 것(macOS가 이 위치만 읽으므로 저장소 밖에 둔다):
#   ~/Library/Services/Vectio로 공유.workflow   빠른 동작
#   ~/.local/bin/vectio-share                    CLI 모드에서 빠른 동작이 부르는 스크립트(macos-share.sh 복사본)
#   ~/.config/vectio/env                         CLI 모드의 허브 주소(빠른 동작은 터미널 환경변수를 받지 못한다)
set -eu

here=$(cd "$(dirname "$0")" && pwd)
name='Vectio로 공유'
workflow="$HOME/Library/Services/$name.workflow"
share_bin="$HOME/.local/bin/vectio-share"
env_file="$HOME/.config/vectio/env"

usage() {
    echo "사용법: $0 [--url <허브 주소>] [--app] [--uninstall]" >&2
    exit 2
}

fail() {
    echo "macos-quick-action.sh: $1" >&2
    exit 1
}

mode=cli
url=''
while [ "$#" -gt 0 ]; do
    case "$1" in
        --url)
            [ "$#" -ge 2 ] || usage
            url=$2
            shift 2
            ;;
        --app)
            mode=app
            shift
            ;;
        --uninstall)
            mode=uninstall
            shift
            ;;
        *) usage ;;
    esac
done

[ "$(uname -s)" = Darwin ] || fail "macOS에서만 실행할 수 있습니다."

refresh_services() {
    # 서비스 목록을 다시 읽게 한다. 실패해도 다음 로그인 때 반영되므로 무시한다.
    /System/Library/CoreServices/pbs -update >/dev/null 2>&1 || true
}

if [ "$mode" = uninstall ]; then
    if [ -d "$workflow" ]; then
        rm -rf "$workflow"
        echo "삭제했습니다: $workflow"
    else
        echo "등록되어 있지 않습니다: $workflow"
    fi
    rm -f "$share_bin"
    refresh_services
    exit 0
fi

# 워크플로 셸 명령에 작은따옴표로 넣으므로 작은따옴표가 든 경로는 받지 않는다.
check_quote() {
    case "$1" in
        *\'*) fail "경로에 작은따옴표가 있어 등록할 수 없습니다: $1" ;;
    esac
}

if [ "$mode" = app ]; then
    app=''
    for candidate in /Applications/Vectio.app "$HOME/Applications/Vectio.app"; do
        if [ -x "$candidate/Contents/MacOS/vectio-app" ]; then
            app=$candidate
            break
        fi
    done
    [ -n "$app" ] || fail "Vectio.app을 /Applications 또는 ~/Applications에서 찾지 못했습니다. SETUP.md 5절로 앱을 먼저 설치하세요."
    check_quote "$app"
    command="exec '$app/Contents/MacOS/vectio-app' --share \"\$@\""
    settings="$HOME/Library/Application Support/kr.aivance.vectio/settings.json"
    if [ ! -f "$settings" ]; then
        echo "주의: 앱에 저장된 허브 주소가 없습니다. Vectio.app을 한 번 실행해 주소를 저장해야 공유가 됩니다." >&2
    fi
else
    # 허브 주소: --url > 현재 VECTIO_URL > 이미 저장된 설정 파일
    [ -n "$url" ] || url=${VECTIO_URL:-}
    if [ -n "$url" ]; then
        case "$url" in
            http://*|https://*) ;;
            *) fail "허브 주소는 http:// 또는 https://로 시작해야 합니다: $url" ;;
        esac
        case "$url" in
            *[!A-Za-z0-9.:/_-]*) fail "허브 주소에 쓸 수 없는 문자가 있습니다: $url" ;;
        esac
        mkdir -p "$(dirname "$env_file")"
        printf "export VECTIO_URL='%s'\n" "$url" > "$env_file"
        echo "허브 주소를 저장했습니다: $url ($env_file)"
    elif [ ! -r "$env_file" ]; then
        fail "허브 주소가 없습니다. --url http://<허브 이름>:18080 을 붙여 다시 실행하세요."
    fi

    # 빠른 동작과 같은 PATH로 vectio를 찾아 미리 알린다
    PATH="$PATH:/opt/homebrew/bin:/usr/local/bin:$HOME/.cargo/bin:$HOME/.local/bin" command -v vectio >/dev/null 2>&1 ||
        fail "vectio를 찾지 못했습니다. SETUP.md 3절로 CLI를 먼저 설치하거나 --app으로 데스크톱 앱에 연결하세요."

    mkdir -p "$(dirname "$share_bin")"
    cp "$here/macos-share.sh" "$share_bin"
    chmod +x "$share_bin"
    check_quote "$share_bin"
    command="exec '$share_bin' \"\$@\""
fi

# XML 특수문자 처리
xml_command=$(printf '%s' "$command" | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g')

rm -rf "$workflow"
mkdir -p "$workflow/Contents"

cat > "$workflow/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>NSServices</key>
	<array>
		<dict>
			<key>NSBackgroundColorName</key>
			<string>background</string>
			<key>NSIconName</key>
			<string>NSActionTemplate</string>
			<key>NSMenuItem</key>
			<dict>
				<key>default</key>
				<string>$name</string>
			</dict>
			<key>NSMessage</key>
			<string>runWorkflowAsService</string>
			<key>NSRequiredContext</key>
			<dict>
				<key>NSApplicationIdentifier</key>
				<string>com.apple.finder</string>
			</dict>
			<key>NSSendFileTypes</key>
			<array>
				<string>public.item</string>
			</array>
		</dict>
	</array>
</dict>
</plist>
EOF

cat > "$workflow/Contents/document.wflow" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>AMApplicationBuild</key>
	<string>534</string>
	<key>AMApplicationVersion</key>
	<string>2.10</string>
	<key>AMDocumentVersion</key>
	<string>2</string>
	<key>actions</key>
	<array>
		<dict>
			<key>action</key>
			<dict>
				<key>AMAccepts</key>
				<dict>
					<key>Container</key>
					<string>List</string>
					<key>Optional</key>
					<true/>
					<key>Types</key>
					<array>
						<string>com.apple.cocoa.string</string>
					</array>
				</dict>
				<key>AMActionVersion</key>
				<string>2.0.3</string>
				<key>AMApplication</key>
				<array>
					<string>Automator</string>
				</array>
				<key>AMParameterProperties</key>
				<dict>
					<key>COMMAND_STRING</key>
					<dict/>
					<key>CheckedForUserDefaultShell</key>
					<dict/>
					<key>inputMethod</key>
					<dict/>
					<key>shell</key>
					<dict/>
					<key>source</key>
					<dict/>
				</dict>
				<key>AMProvides</key>
				<dict>
					<key>Container</key>
					<string>List</string>
					<key>Types</key>
					<array>
						<string>com.apple.cocoa.string</string>
					</array>
				</dict>
				<key>ActionBundlePath</key>
				<string>/System/Library/Automator/Run Shell Script.action</string>
				<key>ActionName</key>
				<string>Run Shell Script</string>
				<key>ActionParameters</key>
				<dict>
					<key>COMMAND_STRING</key>
					<string>$xml_command</string>
					<key>CheckedForUserDefaultShell</key>
					<true/>
					<key>inputMethod</key>
					<integer>1</integer>
					<key>shell</key>
					<string>/bin/sh</string>
					<key>source</key>
					<string></string>
				</dict>
				<key>BundleIdentifier</key>
				<string>com.apple.RunShellScript</string>
				<key>CFBundleVersion</key>
				<string>2.0.3</string>
				<key>CanShowSelectedItemsWhenRun</key>
				<false/>
				<key>CanShowWhenRun</key>
				<true/>
				<key>Category</key>
				<array>
					<string>AMCategoryUtilities</string>
				</array>
				<key>Class Name</key>
				<string>RunShellScriptAction</string>
				<key>InputUUID</key>
				<string>$(uuidgen)</string>
				<key>Keywords</key>
				<array>
					<string>Shell</string>
					<string>Script</string>
					<string>Command</string>
					<string>Run</string>
					<string>Unix</string>
				</array>
				<key>OutputUUID</key>
				<string>$(uuidgen)</string>
				<key>UUID</key>
				<string>$(uuidgen)</string>
				<key>UnlocalizedApplications</key>
				<array>
					<string>Automator</string>
				</array>
				<key>arguments</key>
				<dict>
					<key>0</key>
					<dict>
						<key>default value</key>
						<integer>0</integer>
						<key>name</key>
						<string>inputMethod</string>
						<key>required</key>
						<string>0</string>
						<key>type</key>
						<string>0</string>
						<key>uuid</key>
						<string>0</string>
					</dict>
					<key>1</key>
					<dict>
						<key>default value</key>
						<false/>
						<key>name</key>
						<string>CheckedForUserDefaultShell</string>
						<key>required</key>
						<string>0</string>
						<key>type</key>
						<string>0</string>
						<key>uuid</key>
						<string>1</string>
					</dict>
					<key>2</key>
					<dict>
						<key>default value</key>
						<string></string>
						<key>name</key>
						<string>source</string>
						<key>required</key>
						<string>0</string>
						<key>type</key>
						<string>0</string>
						<key>uuid</key>
						<string>2</string>
					</dict>
					<key>3</key>
					<dict>
						<key>default value</key>
						<string></string>
						<key>name</key>
						<string>COMMAND_STRING</string>
						<key>required</key>
						<string>0</string>
						<key>type</key>
						<string>0</string>
						<key>uuid</key>
						<string>3</string>
					</dict>
					<key>4</key>
					<dict>
						<key>default value</key>
						<string>/bin/sh</string>
						<key>name</key>
						<string>shell</string>
						<key>required</key>
						<string>0</string>
						<key>type</key>
						<string>0</string>
						<key>uuid</key>
						<string>4</string>
					</dict>
				</dict>
				<key>conversionLabel</key>
				<integer>0</integer>
				<key>isViewVisible</key>
				<integer>1</integer>
				<key>location</key>
				<string>309.000000:305.000000</string>
				<key>nibPath</key>
				<string>/System/Library/Automator/Run Shell Script.action/Contents/Resources/Base.lproj/main.nib</string>
			</dict>
			<key>isViewVisible</key>
			<integer>1</integer>
		</dict>
	</array>
	<key>connectors</key>
	<dict/>
	<key>workflowMetaData</key>
	<dict>
		<key>applicationBundleIDsByPath</key>
		<dict/>
		<key>applicationPaths</key>
		<array/>
		<key>inputTypeIdentifier</key>
		<string>com.apple.Automator.fileSystemObject</string>
		<key>outputTypeIdentifier</key>
		<string>com.apple.Automator.nothing</string>
		<key>presentationMode</key>
		<integer>15</integer>
		<key>processesInput</key>
		<false/>
		<key>serviceApplicationBundleID</key>
		<string>com.apple.finder</string>
		<key>serviceApplicationPath</key>
		<string>/System/Library/CoreServices/Finder.app</string>
		<key>serviceInputTypeIdentifier</key>
		<string>com.apple.Automator.fileSystemObject</string>
		<key>serviceOutputTypeIdentifier</key>
		<string>com.apple.Automator.nothing</string>
		<key>serviceProcessesInput</key>
		<false/>
		<key>systemImageName</key>
		<string>NSActionTemplate</string>
		<key>useAutomaticInputType</key>
		<false/>
		<key>workflowTypeIdentifier</key>
		<string>com.apple.Automator.servicesMenu</string>
	</dict>
</dict>
</plist>
EOF

plutil -lint -s "$workflow/Contents/Info.plist" "$workflow/Contents/document.wflow" ||
    fail "워크플로 파일 생성에 실패했습니다: $workflow"
refresh_services

echo "등록했습니다: $workflow"
echo "Finder에서 파일 우클릭 > 빠른 동작 > $name"
