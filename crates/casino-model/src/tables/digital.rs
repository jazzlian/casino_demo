//! digital — 고객 사이트: 온라인 회원, 세션, 로그인 이력, 문의, 공지, FAQ

use crate::dsl::*;

pub fn tables() -> Vec<Table> {
    vec![
        table("digital", "online_account", "온라인회원").desc("고객 사이트 로그인 계정").kind(Kind::Master).rows(138_000).cols([
            col("account_id", "bigint", "계정ID").pk().identity(),
            col("customer_id", "bigint", "고객ID").nn().unique().fk("customer.customer.customer_id"),
            col("login_id", "varchar(50)", "로그인ID").nn().unique(),
            col("password_hash", "varchar(200)", "비밀번호해시").desc("Argon2id PHC 문자열. 생성된 계정은 비어 있어 체험 로그인만 된다"),
            col("account_status", "varchar(2)", "계정상태").nn().default("'01'").desc("01 정상, 02 잠김, 03 탈퇴"),
            col("login_fail_count", "smallint", "연속로그인실패횟수").nn().default("0"),
            col("locked_until", "timestamptz", "잠금해제일시"),
            col("last_login_at", "timestamptz", "최종로그인일시"),
            col("joined_at", "timestamptz", "가입일시").nn(),
        ]),
        table("digital", "web_session", "웹세션")
            .desc("로그인 세션. 토큰은 해시만 저장한다")
            .kind(Kind::Transaction)
            .rows(0)
            .cols([
                col("token_hash", "char(64)", "토큰해시").pk(),
                col("user_type", "varchar(2)", "사용자구분").nn().desc("01 고객, 02 직원"),
                col("account_id", "bigint", "계정ID").fk("digital.online_account.account_id"),
                col("user_id", "varchar(30)", "직원사용자ID").fk("common.app_user.user_id"),
                col("created_at", "timestamptz", "생성일시").nn().default("now()"),
                col("last_seen_at", "timestamptz", "최근접속일시").nn().default("now()"),
                col("expires_at", "timestamptz", "만료일시").nn(),
                col("client_ip", "inet", "접속IP"),
            ])
            .check("(user_type = '01') = (account_id IS NOT NULL)")
            .index(index(["expires_at"])),
        table("digital", "login_history", "로그인이력")
            .desc("고객 사이트 로그인 시도")
            .kind(Kind::History)
            .rows(1_330_000)
            .cols([
                col("login_history_id", "bigint", "로그인이력ID").pk().seq(),
                col("attempted_at", "timestamptz", "시도일시").nn(),
                col("account_id", "bigint", "계정ID").nn().reference("digital.online_account.account_id"),
                col("access_channel", "varchar(2)", "접속채널").nn().desc("01 PC웹, 02 모바일웹"),
                col("client_ip", "inet", "접속IP"),
                col("success_yn", "char(1)", "성공여부").nn(),
            ])
            .index(index(["account_id", "attempted_at"]))
            .partition(monthly("attempted_at", WIN)),
        table("digital", "notice", "공지사항").desc("고객 사이트 공지").kind(Kind::Reference).rows(7).cols([
            col("notice_id", "integer", "공지ID").pk().identity(),
            col("title", "varchar(200)", "제목").nn(),
            col("body", "varchar(4000)", "내용").nn(),
            col("published_date", "date", "게시일").nn(),
            col("pinned_yn", "char(1)", "상단고정여부").nn().default("'N'"),
        ]),
        table("digital", "faq", "자주묻는질문").desc("고객 사이트 FAQ").kind(Kind::Reference).rows(12).cols([
            col("faq_id", "integer", "FAQ ID").pk().identity(),
            col("faq_category", "varchar(2)", "분류").nn().desc("01 객실 예약, 02 멤버십, 03 카지노 이용, 04 개인정보"),
            col("question", "varchar(300)", "질문").nn(),
            col("answer", "varchar(2000)", "답변").nn(),
            col("sort_order", "integer", "정렬순서").nn(),
        ]),
        table("digital", "inquiry", "1:1문의")
            .desc("고객 문의와 답변")
            .kind(Kind::Transaction)
            .rows(9000)
            .cols([
                col("inquiry_id", "bigint", "문의ID").pk().identity(),
                col("customer_id", "bigint", "고객ID").nn().fk("customer.customer.customer_id"),
                col("inquiry_category", "varchar(2)", "분류").nn().desc("01 객실 예약, 02 멤버십, 03 카지노 이용, 04 개인정보"),
                col("title", "varchar(200)", "제목").nn(),
                col("body", "varchar(2000)", "내용").nn(),
                col("asked_at", "timestamptz", "문의일시").nn(),
                col("inquiry_status", "varchar(2)", "문의상태").nn().default("'01'").desc("01 답변 대기, 02 답변 완료"),
                col("answer", "varchar(2000)", "답변"),
                col("answered_at", "timestamptz", "답변일시"),
                col("answered_by", "varchar(30)", "답변자").fk("common.app_user.user_id"),
            ])
            .index(index(["customer_id"]))
            .index(index(["inquiry_status", "asked_at"])),
    ]
}
