# Pagus 셋업 및 배포 가이드

파구스(Pagus)를 소스에서 설치하고 실행·배포하는 방법을 설명한다. Pagus는 CodeIgniter 4와 MySQL을 사용하며, 웹 서버의 document root는 `public/` 디렉터리로 지정하는 것이 가장 안전하다. 호스팅에서 document root를 변경할 수 없는 경우에는 아래의 대체 배치 절차를 따른다.

아래 문서의 `https://your-domain.example/`와 `your-domain.example`은 실제 서비스 도메인으로 교체한다. 예시 도메인을 그대로 사용하지 않는다.

## 1. 필요한 환경

### 개발·테스트 환경

- PHP 8.2 이상 및 CodeIgniter 4 요구 확장
- Composer
- MySQL 8.0 이상
- Kakao Developers 앱(지도·주소·장소 검색을 사용할 때)
- Groq API 키(관리자 화면의 AI 카테고리 추천을 사용할 때)

### 웹호스팅 환경

- PHP 8.2 이상
- MySQL 8.0 이상
- Composer 또는 서버에 업로드할 준비가 된 Composer 의존성
- `public/`을 document root로 지정할 수 있는 호스팅(권장) 또는 document root 대체 배치가 가능한 호스팅
- 가능하면 SSH 또는 호스팅 터미널(마이그레이션·시딩 실행용)
- Groq API 키(관리자 화면의 AI 카테고리 추천을 사용할 때)

### 가상서버(VPS) 환경

- Ubuntu 등 Linux 서버
- Apache 2.4 + PHP-FPM(`mod_proxy_fcgi`) 또는 Nginx + PHP-FPM
- PHP 8.2 이상 및 MySQL 8.0 이상
- 도메인 DNS를 서버 IP로 연결할 권한
- HTTPS 인증서 발급 환경
- Groq API 키(관리자 화면의 AI 카테고리 추천을 사용할 때)

PHP·Composer·MySQL 설치 여부는 다음으로 확인한다.

```bash
php --version
composer --version
mysql --version
```

## 2. 소스 받기와 의존성 준비

먼저 사용자가 원하는 작업 디렉터리에서 Git 저장소를 받는다. 아래 `~/projects`는 예시이므로 원하는 디렉터리로 바꿔도 된다.

```bash
mkdir -p ~/projects
cd ~/projects
git clone https://github.com/pushwing/varius.git
cd varius/Pagus
pwd
```

clone이 끝나면 모노레포가 다음과 같이 만들어진다.

```text
~/projects/varius/
├── AGENTS.md
├── README.md
├── Iter/
├── Pagus/
│   ├── app/
│   ├── public/
│   ├── spark
│   ├── composer.json
│   └── .env.example
└── rtic/
```

이후 모든 Pagus 명령은 `composer.json`과 `spark`가 있는 `~/projects/varius/Pagus`에서 실행한다. 사용자가 다른 곳에 clone했다면 그 경로의 `varius/Pagus`로 바꾼다.

```bash
cd ~/projects/varius/Pagus
composer install
```

모노레포 상위 디렉터리에서 실행하면 Pagus의 `.env`, `vendor/`, `spark`를 찾지 못할 수 있다.

환경 설정 파일을 만든다.

```bash
cp .env.example .env
php spark key:generate
```

이미 `.env`가 있으면 덮어쓰지 않는다. `.env`, API 키, 데이터베이스 비밀번호는 커밋·공개하지 않는다.

## 3. 서비스 도메인 설정

`app.baseURL`은 현재 접근할 주소로 설정한다. 프로토콜을 포함하고 끝에 `/`를 붙인다. `php spark serve`로 테스트할 때는 아래 로컬 주소를 사용한다.

```dotenv
# php spark serve 테스트 주소
app.baseURL = 'http://localhost:8080/'
```

다음 항목은 같은 호스트를 기준으로 맞춰야 한다.

1. `.env`의 `app.baseURL`
2. 웹 서버의 virtual host/server name과 TLS 인증서
3. `app/Config/App.php`의 `allowedHostnames`
4. Kakao Developers의 Web 플랫폼 허용 도메인

운영 도메인이 `food.example.com`이라면 `app.baseURL`은 `https://food.example.com/`, Kakao Web 플랫폼 도메인은 `https://food.example.com`으로 설정한다. 도메인을 바꿀 때 네 항목을 함께 확인한다. 테스트 주소를 `localhost`로 사용할 때는 `app/Config/App.php`의 `allowedHostnames`에 `localhost`와 `127.0.0.1`을 등록한다.

## 4. MySQL 데이터베이스 준비

호스팅 패널 또는 MySQL 관리자 계정으로 서비스 전용 데이터베이스와 사용자를 만든다. 실제 운영 환경에서는 아래 값을 강한 비밀번호로 교체한다.

```sql
CREATE DATABASE pagus
    CHARACTER SET utf8mb4
    COLLATE utf8mb4_unicode_ci;

CREATE USER 'pagus'@'localhost' IDENTIFIED BY '강한_데이터베이스_비밀번호';
GRANT ALL PRIVILEGES ON pagus.* TO 'pagus'@'localhost';
FLUSH PRIVILEGES;
```

호스팅 업체가 데이터베이스명·사용자명에 계정 접두사를 붙이면 패널에 표시된 전체 값을 사용한다. `.env`에 다음 값을 입력한다.

```dotenv
database.default.hostname = localhost
database.default.database = pagus
database.default.username = pagus
database.default.password = 강한_데이터베이스_비밀번호
database.default.DBDriver = MySQLi
database.default.port = 3306
```

테스트 DB와 운영 DB를 반드시 분리한다. 운영 DB를 테스트·rollback 대상으로 사용하지 않는다.

## 5. Kakao 설정

Kakao Maps 지도와 운영자 화면의 주소·장소 검색을 사용하려면 Kakao Developers에서 앱을 만들고 두 종류의 키를 발급받아야 한다.

### 5.1 Kakao Developers에서 앱과 키 만들기

1. [Kakao Developers](https://developers.kakao.com/)에 로그인한다.
2. `내 애플리케이션`에서 `애플리케이션 추가하기`를 선택한다.
3. 앱 이름과 필요한 사업자 정보를 입력해 앱을 생성한다.
4. 생성한 앱의 `앱 키` 화면에서 다음 두 값을 확인한다.
   - `REST API 키`: 서버 주소 검색·장소 참고 데이터 검색용
   - `JavaScript 키`: 브라우저 Kakao Maps SDK용
5. 앱의 플랫폼 설정에서 `Web 플랫폼 등록`을 선택한다.
6. 실제 서비스의 웹 도메인을 등록한다.
   - 운영: `https://your-domain.example`
   - 개발: 현재 개발에 사용하는 별도 호스트
7. Kakao Maps JavaScript SDK와 Kakao Local API를 사용할 수 있는지 앱 설정과 사용량 화면에서 확인한다.

Kakao Developers의 메뉴명·승인 조건은 변경될 수 있으므로 현재 콘솔 안내를 우선한다. JavaScript 키는 브라우저에 노출되므로 Web 플랫폼 도메인 제한을 반드시 설정한다.

### 5.2 `.env`에 키 입력하기

Pagus 디렉터리의 `.env`를 열어 다음 값을 입력한다.

```dotenv
# Kakao Developers의 REST API 키
kakaolocal.apiKey = 발급받은_REST_API_키

# Kakao Developers의 JavaScript 키
kakaomaps.jsKey = 발급받은_JavaScript_키
```

- `kakaolocal.apiKey`는 운영자 맛집 등록 화면의 주소 검색과 장소 참고 데이터 검색에 사용한다.
- `kakaomaps.jsKey`는 공개 화면의 지도 SDK에 사용한다.
- 두 키는 서로 바꾸어 입력하면 안 된다.
- 키가 없거나 외부 API가 실패하면 운영자는 주소·좌표를 직접 입력할 수 있다.
- 키는 코드·로그·스크린샷·커밋에 넣지 않는다.

### 5.3 Groq 설정

관리자 맛집 등록·수정 화면에서 상호에 맞는 카테고리를 추천하려면 [Groq Console](https://console.groq.com/)에서 API 키를 발급받는다. Groq API 키는 서버에서만 사용하며 브라우저에 노출하지 않는다.

Pagus 디렉터리의 `.env`에 다음 값을 입력한다.

```dotenv
# Groq Console에서 발급한 서버용 API 키
groq.apiKey = 발급받은_Groq_API_키

# 선택 사항: 기본값은 llama-3.1-8b-instant
# groq.model = llama-3.1-8b-instant
```

- 운영자 맛집 등록·수정 화면에서 상호를 입력하고 `AI 카테고리 추천`을 누르거나 상호 입력란을 벗어나면 추천을 요청한다.
- 추천 대상은 현재 활성화된 카테고리뿐이며, 추천 결과는 운영자가 저장 전에 직접 확인·수정해야 한다.
- API 키가 없거나 호출이 실패하거나 유효하지 않은 카테고리 ID가 반환되면 카테고리를 자동 저장하지 않고 직접 선택할 수 있게 한다.
- Groq API 키와 응답 내용은 로그·화면·커밋에 남기지 않는다.

설정 후 관리자 계정으로 로그인해 `/admin/restaurants/new`에서 상호를 입력하고 추천 결과가 활성 카테고리 체크박스에 반영되는지 확인한다. Groq 키를 임시로 비활성화했을 때도 오류 메시지와 함께 수동 카테고리 선택이 가능한지 확인한다.

### 5.4 SEO·GEO 설정(선택)

`app/Config/Seo.php`의 값은 다른 설정과 같은 방식으로 `.env`에서 덮어쓴다. 값을 넣지 않으면 검증 메타 태그가 생략되고 AI 크롤러는 기본 허용된다.

```dotenv
# Google Search Console `HTML 태그` 방식 소유 확인 코드(content 속성 값만)
seo.googleVerify = 발급받은_Google_인증코드

# Bing Webmaster Tools 소유 확인 코드(content 속성 값만)
seo.bingVerify = 발급받은_Bing_인증코드

# GPTBot·PerplexityBot 등 AI 검색/학습 크롤러 허용 여부(기본 true)
# false로 두면 robots.txt에서 AI 크롤러 섹션이 빠지고 AI 검색 인용(GEO) 노출 기회도 줄어든다
seo.aiCrawlersAllow = true
```

`app.baseURL`(§3)이 실제 서비스 도메인으로 정확히 설정되어 있어야 canonical·OG·JSON-LD·sitemap.xml·robots.txt·llms.txt의 절대 URL이 올바르게 생성된다. `.env`를 바꾼 뒤에는 `/`, `/restaurants/{id}`를 열어 페이지 소스에서 `<link rel="canonical">`과 JSON-LD `<script type="application/ld+json">` 값이 실제 도메인을 가리키는지 확인한다.

배포 후에는 다음을 등록한다.

1. [Google Search Console](https://search.google.com/search-console)에 속성을 등록하고 `https://your-domain.example/sitemap.xml`을 제출한다.
2. [Bing Webmaster Tools](https://www.bing.com/webmasters)에 사이트를 등록하고 동일하게 sitemap을 제출한다(ChatGPT Search는 Bing 색인에 의존하므로 등록을 권장한다).
3. [Google Rich Results Test](https://search.google.com/test/rich-results)로 맛집 상세 페이지의 JSON-LD(FoodEstablishment) 오류 여부를 확인한다.

## 6. 마이그레이션과 운영자 계정

### 6.1 실행 위치

마이그레이션과 시딩은 반드시 `composer.json`과 `spark`가 있는 Pagus 디렉터리에서 실행한다.

```bash
cd ~/projects/varius/Pagus
pwd
```

`pwd`가 Pagus 경로인지 확인한 뒤 명령을 실행한다. 모노레포 상위 경로에서 `php spark`를 실행하지 않는다.

### 6.2 마이그레이션 실행

마이그레이션 파일은 `app/Database/Migrations/`에 있고, 적용 이력은 DB의 `migrations` 테이블에 저장된다.

```bash
cd ~/projects/varius/Pagus
php spark migrate:status
php spark migrate
php spark migrate:status
```

`php spark migrate`는 테이블과 인덱스를 만들거나 변경한다. 운영자 계정은 다음 시딩 단계에서 생성한다. 새 버전의 소스를 배포할 때도 소스 파일을 교체한 뒤 같은 위치에서 `php spark migrate`를 실행한다.

### 6.3 운영자 이메일·비밀번호 설정

최초 운영자 계정의 이메일과 비밀번호는 Pagus 디렉터리의 `.env`에서 수정한다.

아래 이메일은 예시일 뿐이다. 실제로 사용할 이메일 주소로 직접 바꿔 입력한다.

```dotenv
PAGUS_ADMIN_EMAIL = 내가_사용할_운영자_이메일@example.com
PAGUS_ADMIN_PASSWORD = 내가_사용할_12자_이상의_강한_비밀번호
```

이 값은 `app/Database/Seeds/RoleAndAdminSeeder.php`가 시딩할 때 읽는다.

- `PAGUS_ADMIN_PASSWORD`는 12자 이상이어야 한다.
- 비밀번호는 `password_hash()`로 해시되어 저장된다.
- `PAGUS_ADMIN_EMAIL`은 로그인에 사용할 원하는 이메일 주소로 설정한다. 문서의 예시 주소를 그대로 사용할 필요가 없다.
- `PAGUS_ADMIN_EMAIL`을 생략하면 코드의 기본 이메일이 사용되므로 운영 환경에서는 반드시 직접 설정한다.
- 기존에 같은 이메일의 사용자가 있으면 시더는 계정을 새로 만들지 않는다. `.env`만 수정하고 다시 시딩해도 기존 이메일·비밀번호는 바뀌지 않는다.
- 현재 웹 화면에는 운영자 이메일·비밀번호 변경 및 재설정 기능이 없다. 운영 계정 변경은 별도의 보안된 운영 절차를 마련한 뒤 수행한다.

### 6.4 시딩 실행

마이그레이션을 먼저 완료한 뒤 같은 Pagus 디렉터리에서 실행한다.

```bash
cd ~/projects/varius/Pagus
php spark db:seed DatabaseSeeder
```

`.env`를 수정하지 않고 한 번의 명령에만 계정 값을 지정하려면 다음처럼 실행한다.

```bash
cd ~/projects/varius/Pagus
PAGUS_ADMIN_EMAIL='내가_사용할_운영자_이메일@example.com' \
PAGUS_ADMIN_PASSWORD='내가_사용할_12자_이상의_강한_비밀번호' \
php spark db:seed DatabaseSeeder
```

`DatabaseSeeder`가 `RoleAndAdminSeeder`를 호출해 `admin` 역할과 운영자 계정을 만든다. 마이그레이션을 먼저 실행하지 않으면 `roles`·`users` 테이블이 없어 시딩할 수 없다.

시딩 후 `/login`에서 로그인하고 `/admin`에 접근한다. `/admin`이 `/login`으로 이동하면 시딩 여부, 이메일, 비밀번호, 사용자 활성 상태를 확인한다.

### 6.5 마이그레이션 되돌리기

로컬 테스트 데이터베이스에서만 실행한다.

```bash
cd ~/projects/varius/Pagus
php spark migrate:rollback
```

이 명령은 가장 최근 마이그레이션 배치를 되돌린다. 운영 데이터베이스에 실행하지 말고, 데이터가 있는 환경에서는 먼저 백업과 복구 절차를 확인한다.

## 7. 쓰기 디렉터리

세션과 사진은 웹 루트가 아닌 `writable/` 아래에 저장한다.

```bash
cd ~/projects/varius/Pagus
mkdir -p writable/session writable/uploads/restaurants
```

웹 서버를 실행하는 계정이 두 디렉터리에 쓸 수 있어야 한다. 사진은 JPG·PNG·WebP만 허용하며 파일당 5MB 이하로 제한한다. `public/` 전체를 쓰기 가능하게 만들지 않는다.

## 8. 테스트 실행

개발자가 소스를 수정하거나 설치 상태를 확인할 때 사용하는 절차다. 운영 서비스는 이 개발 서버를 인터넷에 직접 노출하지 않는다.

```bash
cd ~/projects/varius/Pagus
php spark serve
```

브라우저에서 `http://localhost:8080/`으로 접속한다. 접속되지 않으면 `app.baseURL`이 `http://localhost:8080/`인지, `app/Config/App.php`의 `allowedHostnames`에 `localhost`가 있는지 확인한다.

코드 품질 테스트:

```bash
cd ~/projects/varius/Pagus
composer check
composer analyse
composer test
```

## 9. 웹호스팅에 배포하기

공유 웹호스팅은 관리 패널의 기능과 권한이 업체마다 다르다. 아래 순서에서 호스팅 패널의 실제 메뉴명을 사용한다.

### 9.1 도메인과 데이터베이스

1. 호스팅에 도메인을 연결하고 HTTPS를 활성화한다.
2. MySQL 데이터베이스와 전용 사용자를 만든다.
3. 실제 서비스 도메인으로 `.env`의 `app.baseURL`을 설정한다.
4. `.env`의 DB 접속 정보와 Kakao 키를 입력한다.
5. `app/Config/App.php`의 `allowedHostnames`에 실제 호스트가 포함되어 있는지 확인한다.

### 9.2 파일 업로드와 document root

먼저 Git 저장소 전체를 호스팅 계정에 받거나 업로드한다. 저장소를 받은 뒤 Pagus 애플리케이션은 `varius/Pagus/` 아래에 있다.

```bash
cd /home/계정
git clone https://github.com/pushwing/varius.git
cd varius/Pagus
```

애플리케이션 파일과 공개 웹 루트는 분리한다.

```text
/home/계정/varius/                # Git clone 결과
/home/계정/varius/Pagus/          # app, system, writable, vendor, .env
/home/계정/public_html/           # 호스팅이 제공하는 실제 document root
```

다음 두 방식 중 호스팅이 지원하는 방식을 선택한다.

#### 방법 A: document root를 `Pagus/public`으로 지정할 수 있는 경우

호스팅 패널의 도메인 설정에서 document root를 다음으로 지정한다.

```text
/home/계정/varius/Pagus/public
```

이 방식에서는 `public/index.php`, `public/.htaccess`, `public/assets/`를 그대로 사용한다. document root를 `/home/계정/varius` 또는 `/home/계정/varius/Pagus` 전체로 지정하지 않는다.

#### 방법 B: document root를 `public_html`에서 바꿀 수 없는 경우

`public_html`에는 `Pagus/public/`의 공개 파일만 복사한다. `app/`, `system/`, `writable/`, `vendor/`, `.env`는 `public_html` 안에 두지 않는다.

```bash
cd /home/계정/varius/Pagus
cp -R public/. /home/계정/public_html/
```

그 다음 `/home/계정/public_html/index.php`를 열고 다음 줄을 수정한다.

```php
// 기존: public 디렉터리에서 한 단계 위의 app을 찾는 경로
require FCPATH . '../app/Config/Paths.php';

// 변경: 실제 clone 위치의 app을 절대 경로로 지정
require '/home/계정/varius/Pagus/app/Config/Paths.php';
```

`/home/계정/varius/Pagus`는 실제 clone 위치로 바꾼다. `index.php`의 절대 경로가 실제 `app/Config/Paths.php`를 가리키지 않으면 500 오류 또는 `Paths.php`를 찾지 못하는 오류가 발생한다.

Apache 호스팅이라면 `public/.htaccess`도 `public_html/.htaccess`로 복사하고 `mod_rewrite`와 `.htaccess` 재작성 허용이 활성화되어야 한다. `.htaccess`를 사용할 수 없는 호스팅은 URL rewrite 설정을 패널에서 별도로 등록해야 한다. rewrite를 지원하지 않는 호스팅에서는 `/restaurants/1` 같은 경로가 동작하지 않으므로 배포 전에 지원 여부를 확인한다.

두 방식 모두 `.env`는 `/home/계정/varius/Pagus/.env`에 두고, `writable/`은 `/home/계정/varius/Pagus/writable/`에 둔다. `public_html`에 `.env`, `app/`, `writable/`를 복사하지 않는다. 복사 후 브라우저에서 `.env`나 PHP 소스가 다운로드되지 않는지 확인한다.

### 9.3 Composer와 초기화

SSH 또는 호스팅 터미널이 있으면 서버에서 실행한다.

```bash
cd /home/계정/varius/Pagus
composer install --no-dev --optimize-autoloader
php spark key:generate
php spark migrate:status
php spark migrate
php spark db:seed DatabaseSeeder
mkdir -p writable/session writable/uploads/restaurants
```

호스팅에서 Composer나 PHP CLI를 제공하지 않으면 배포 전에 같은 PHP 주 버전 환경에서 `composer install --no-dev --optimize-autoloader`를 실행해 `vendor/`를 함께 업로드한다. 그래도 `php spark migrate`와 `db:seed`를 실행할 SSH·터미널이 없다면 호스팅 업체에 CLI 실행 방법을 확인한 뒤 배포한다. SQL로 migration 테이블을 임의 조작하지 않는다.

### 9.4 웹호스팅 확인

- PHP 버전과 필요한 확장이 활성화되어 있는지 확인한다.
- URL rewrite와 `public/index.php` 연결이 정상인지 확인한다.
- `writable/session`과 `writable/uploads/restaurants`의 웹 서버 쓰기 권한을 확인한다.
- HTTPS에서 `app.baseURL`과 Kakao Web 플랫폼 도메인이 일치하는지 확인한다.
- `/`, `/restaurants/{id}`, `/login`, `/admin`을 실제 도메인에서 확인한다.
- 비공개 맛집이 공개 화면에 노출되지 않는지 확인한다.
- `/sitemap.xml`, `/robots.txt`, `/llms.txt`가 실제 도메인에서 200으로 응답하고 절대 URL이 정확한지 확인한다(§5.4).

## 10. 가상서버(VPS)에 배포하기

Linux VPS에서는 PHP를 PHP-FPM으로 실행하고, 앞단 웹 서버로 Apache 또는 Nginx 중 사용하는 웹 서버에 맞춰 설정한다. 아래의 계정·경로·도메인·PHP 버전은 실제 서버 값으로 교체한다. 두 방식 모두 웹 서버의 document root는 반드시 `Pagus/public/`으로 지정한다.

### 10.1 서버 준비

1. DNS의 A/AAAA 레코드를 서버 IP로 연결한다.
2. 다음 두 구성 중 하나를 선택해 설치한다.
   - Apache 2.4(mpm_event + `mod_proxy_fcgi`), PHP 8.2 이상, PHP-FPM, 필요한 PHP 확장, MySQL, Composer
   - Nginx, PHP 8.2 이상, PHP-FPM, 필요한 PHP 확장, MySQL, Composer
3. 배포 전용 사용자와 애플리케이션 디렉터리를 만든다.
4. 방화벽에서 HTTP(80)와 HTTPS(443)만 외부에 연다. MySQL(3306)과 PHP-FPM 소켓·포트는 외부에 공개하지 않는다.

### 10.2 소스 배포와 환경 설정

이 프로젝트의 GitHub 저장소 주소는 `https://github.com/pushwing/varius.git`이다. VPS에서는 저장소 전체를 clone한 뒤 `Pagus/` 디렉터리로 이동한다.

```bash
sudo mkdir -p /var/www/varius
sudo chown -R deploy:www-data /var/www/varius
cd /var/www/varius
git clone https://github.com/pushwing/varius.git .
cd Pagus
composer install --no-dev --optimize-autoloader
cp .env.example .env
php spark key:generate
```

`.env`에는 운영 도메인, 운영 DB 접속 정보, Kakao 키, 운영자 계정 값을 입력한다. `.env`는 Git 저장소와 웹 서버 document root에 두지 않는다.

```dotenv
CI_ENVIRONMENT = production
app.baseURL = 'https://your-domain.example/'
database.default.hostname = localhost
database.default.database = pagus
database.default.username = pagus
database.default.password = 운영_DB_비밀번호
database.default.DBDriver = MySQLi
database.default.port = 3306
PAGUS_ADMIN_EMAIL = 내가_사용할_운영자_이메일@example.com
PAGUS_ADMIN_PASSWORD = 내가_사용할_운영자_초기_비밀번호_12자_이상
kakaolocal.apiKey = 운영_REST_API_키
kakaomaps.jsKey = 운영_JavaScript_키
```

### 10.3 Apache + PHP-FPM 설정 예시

Apache는 `.php` 요청을 `mod_proxy_fcgi`로 PHP-FPM 소켓(`/run/php/php8.2-fpm.sock`)에 넘긴다. `a2enconf php8.2-fpm`이 이 연결(`SetHandler "proxy:unix:/run/php/php8.2-fpm.sock|fcgi://localhost"`)을 켠다. Ubuntu/Debian 계열의 예시는 다음과 같다(실제 PHP 버전에 맞춰 패키지명을 바꾼다).

```bash
sudo apt install apache2 php8.2-fpm php8.2-mysql php8.2-curl php8.2-mbstring php8.2-xml php8.2-intl php8.2-zip
sudo a2dismod php8.2 mpm_prefork 2>/dev/null; sudo a2enmod mpm_event
sudo a2enmod proxy_fcgi setenvif rewrite
sudo a2enconf php8.2-fpm
sudo systemctl enable --now php8.2-fpm apache2
```

사진 업로드 상한(`upload_max_filesize = 6M`, `post_max_size = 40M`)은 PHP-FPM이 읽는 `public/.user.ini`에 있다(`public/.htaccess`의 `php_value`는 mod_php 전용이라 무시된다). `.user.ini` 변경은 `user_ini.cache_ttl`(기본 300초) 뒤 반영된다. 서버 `php.ini`에서 `user_ini.filename`을 비워 두었다면 `/etc/php/8.2/fpm/php.ini`에 같은 값을 넣고 `sudo systemctl restart php8.2-fpm`으로 반영한다.

`/etc/apache2/sites-available/varius-pagus.conf`에 VirtualHost를 만든다.

```apache
<VirtualHost *:80>
    ServerName your-domain.example
    DocumentRoot /var/www/varius/Pagus/public

    <Directory /var/www/varius/Pagus/public>
        AllowOverride All
        Require all granted
        Options FollowSymLinks
    </Directory>

    ErrorLog ${APACHE_LOG_DIR}/varius-pagus-error.log
    CustomLog ${APACHE_LOG_DIR}/varius-pagus-access.log combined
</VirtualHost>
```

`AllowOverride All`은 `public/.htaccess`의 CodeIgniter rewrite 규칙을 사용하기 위한 설정이다. Apache가 `public/` 밖의 `app/`, `system/`, `writable/`, `vendor/`, `.env`를 웹으로 제공하지 않도록 `DocumentRoot`를 `/var/www/varius/Pagus` 전체로 지정하지 않는다.

```bash
sudo a2ensite varius-pagus.conf
sudo apachectl configtest
sudo systemctl reload apache2
```

중요한 조건은 Apache에서 `.php` 파일이 PHP-FPM으로 처리되고(`apachectl -M | grep -E 'proxy_fcgi|mpm_event'`), `public/.htaccess` rewrite가 동작하는 것이다.

### 10.4 Nginx + PHP-FPM 설정 예시

`/etc/nginx/sites-available/pagus`에 다음과 같이 `Pagus/public/`을 root로 지정한다. Nginx를 선택한 경우에만 PHP-FPM 소켓을 설정한다.

```nginx
server {
    listen 80;
    server_name your-domain.example;
    root /var/www/varius/Pagus/public;
    index index.php;

    location / {
        try_files $uri $uri/ /index.php?$query_string;
    }

    location ~ \.php$ {
        include snippets/fastcgi-php.conf;
        fastcgi_pass unix:/run/php/php8.2-fpm.sock;
    }

    location ~ /\. {
        deny all;
    }
}
```

PHP-FPM 소켓 경로는 서버에 설치된 PHP 버전에 맞춘다.

```bash
sudo ln -s /etc/nginx/sites-available/pagus /etc/nginx/sites-enabled/pagus
sudo nginx -t
sudo systemctl reload nginx
```

그 다음 인증서를 발급하고 HTTP에서 HTTPS로 리다이렉트한다. 인증서 발급 도구와 운영 방식은 서버 배포 환경에 맞춘다.

### 10.5 권한과 초기화

소스 전체를 웹 서버 쓰기 권한으로 만들지 말고, 애플리케이션 실행에 필요한 디렉터리만 허용한다.

```bash
cd /var/www/varius/Pagus
mkdir -p writable/session writable/uploads/restaurants
sudo chown -R deploy:www-data writable
sudo chmod -R u=rwX,g=rwX,o= writable

php spark migrate:status
php spark migrate
php spark db:seed DatabaseSeeder
```

초기화 명령은 운영 DB 백업과 접속 정보를 확인한 뒤 한 번 실행한다. 배포 자동화에서는 migration을 동시에 여러 번 실행하지 않도록 잠금·단일 배포 작업을 사용한다.

### 10.6 VPS 배포 후 확인

- `curl -I https://your-domain.example/`가 정상 HTTP 응답을 반환하는지 확인한다.
- 선택한 웹 서버와 PHP 실행 방식의 로그에 오류가 없는지 확인한다.
  - Apache + PHP-FPM: `sudo journalctl -u apache2 -n 100 --no-pager`, `sudo journalctl -u php8.2-fpm -n 100 --no-pager` 및 Apache error log
  - Nginx + PHP-FPM: `sudo journalctl -u nginx -n 100 --no-pager`, `sudo journalctl -u php8.2-fpm -n 100 --no-pager`
- 공개 지도, Kakao 키, 운영자 로그인, 사진 업로드, 후기와 문의를 확인한다.
- `.env`, `app/`, `writable/`, `vendor/`가 HTTP로 직접 다운로드되지 않는지 확인한다.
- 운영자 계정의 초기 비밀번호를 안전하게 관리하고 재사용하지 않는다.
- `/sitemap.xml`, `/robots.txt`, `/llms.txt`가 실제 도메인에서 200으로 응답하는지 확인한다(§5.4).

## 11. 운영 중 업데이트

새 소스를 배포할 때는 백업 후 다음 순서로 진행한다.

```bash
cd /배포된/varius/Pagus
git pull --ff-only
composer install --no-dev --optimize-autoloader
php spark migrate:status
php spark migrate
```

시딩은 기존 계정과 데이터를 갱신하지 않으므로 매 배포마다 실행하지 않는다. 새 seed가 필요한 경우 변경 내용을 확인한 뒤 별도로 실행한다.

## 12. 문제 해결

- `Class ... not found`: Pagus 디렉터리에서 `composer install` 또는 `composer dump-autoload --no-interaction`을 실행한다.
- `php spark`를 찾지 못함: `pwd`로 현재 경로가 `composer.json`과 `spark`가 있는 Pagus 디렉터리인지 확인한다.
- DB 연결 실패: MySQL 실행 상태와 `.env`의 hostname·database·username·password·port를 확인한다.
- migration 실패: `php spark migrate:status`와 애플리케이션 로그를 먼저 확인하며, `migrations` 테이블을 직접 수정하지 않는다.
- 로그인 실패: `.env`를 바꿔도 기존 동일 이메일 계정은 갱신되지 않는다는 점을 확인한다.
- 세션·사진 저장 실패: `writable/session`과 `writable/uploads/restaurants`의 존재·소유자·쓰기 권한을 확인한다.
- 지도 미표시: `kakaomaps.jsKey`, 실제 `app.baseURL` 호스트, Kakao Web 플랫폼 허용 도메인을 확인한다.
- 주소·장소 검색 실패: `kakaolocal.apiKey`, 외부 API 사용량과 서버의 HTTPS 통신 가능 여부를 확인한다.
- 404 또는 PHP 파일 다운로드: 웹 서버 document root가 `Pagus/public`인지와 rewrite 설정을 확인한다.
