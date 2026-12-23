<?php

declare(strict_types=1);

namespace App\Commands;

use App\Models\UserModel;
use CodeIgniter\CLI\BaseCommand;
use CodeIgniter\CLI\CLI;

/**
 * 운영자 계정을 만들거나 비밀번호를 다시 발급한다.
 * 비밀번호는 셸 기록·설정 파일에 남지 않도록 입력받지 않고 무작위로 만들어 한 번만 보여 준다.
 */
final class AdminCreate extends BaseCommand
{
    protected $group = 'Pagus';
    protected $name = 'admin:create';
    protected $description = '운영자 계정을 만들고 비밀번호를 한 번 출력합니다.';
    protected $usage = 'admin:create <email> [--reset]';
    protected $arguments = ['email' => '운영자 이메일'];
    protected $options = ['--reset' => '기존 운영자의 비밀번호를 새로 발급합니다.'];

    public function run(array $params): int
    {
        $email = trim((string) ($params[0] ?? ''));
        if (filter_var($email, FILTER_VALIDATE_EMAIL) === false) {
            CLI::error('올바른 이메일을 지정하세요. 예: php spark admin:create me@example.com');

            return EXIT_USER_INPUT;
        }

        $users = model(UserModel::class);
        $user = $users->where('email', $email)->first();
        $isReset = array_key_exists('reset', $params);
        if (is_array($user) !== $isReset) {
            CLI::error($isReset
                ? '해당 이메일의 운영자가 없습니다.'
                : '이미 있는 운영자입니다. 비밀번호를 다시 발급하려면 --reset 을 붙이세요.');

            return EXIT_USER_INPUT;
        }

        $password = rtrim(strtr(base64_encode(random_bytes(18)), '+/', '-_'), '=');
        $hash = password_hash($password, PASSWORD_DEFAULT);
        $saved = is_array($user)
            ? $users->update((int) $user['id'], ['password_hash' => $hash])
            : $users->insert(['role_id' => $this->adminRoleId(), 'email' => $email, 'password_hash' => $hash, 'name' => '파구스 운영자', 'is_active' => 1]);
        if ($saved === false) {
            CLI::error('계정을 저장하지 못했습니다.');

            return EXIT_DATABASE;
        }

        CLI::write("완료: {$email}", 'green');
        CLI::write("비밀번호(지금만 표시): {$password}");
        CLI::write('비밀번호 관리자에 바로 저장하세요. 잃어버리면 --reset 으로 다시 발급합니다.', 'yellow');

        return EXIT_SUCCESS;
    }

    private function adminRoleId(): int
    {
        $db = db_connect();
        $role = $db->table('roles')->where('name', 'admin')->get()->getRowArray();
        if (is_array($role)) {
            return (int) $role['id'];
        }
        $db->table('roles')->insert(['name' => 'admin']);

        return (int) $db->insertID();
    }
}
