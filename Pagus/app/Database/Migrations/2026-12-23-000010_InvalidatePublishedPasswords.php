<?php

declare(strict_types=1);

namespace App\Database\Migrations;

use CodeIgniter\Database\Migration;

/**
 * 설정 예시와 설치 문서에 적혀 있던 비밀번호를 그대로 쓰는 계정의 비밀번호를 무효화한다.
 * 복구: `php spark admin:create <이메일> --reset`
 */
final class InvalidatePublishedPasswords extends Migration
{
    // 이미 공개된 예시 값이라 비교용으로만 남긴다
    private const PUBLISHED_PASSWORDS = [
        'change-this-password',
        '12자 이상인 초기 비밀번호',
        '내가_사용할_12자_이상의_강한_비밀번호',
        '내가_사용할_운영자_초기_비밀번호_12자_이상',
    ];

    public function up(): void
    {
        $users = $this->db->table('users')->select('id, password_hash')->get()->getResultArray();
        foreach ($users as $user) {
            foreach (self::PUBLISHED_PASSWORDS as $password) {
                if (! password_verify($password, (string) $user['password_hash'])) {
                    continue;
                }
                $this->db->table('users')->where('id', $user['id'])->update([
                    'password_hash' => password_hash(bin2hex(random_bytes(32)), PASSWORD_DEFAULT),
                    'updated_at' => date('Y-m-d H:i:s'),
                ]);
                break;
            }
        }
    }

    public function down(): void
    {
        // 공개된 비밀번호를 되살리지 않는다
    }
}
