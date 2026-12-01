//! The prompts of a chapter's translation or rewrite.

use crate::modules::translate::langs::AUTO;
use crate::shared::lang_name;

fn style_rule(style: &str) -> &'static str {
    match style {
        "literal" => "stay close to the original meaning and wording, adding nothing, while still using correct sentence order",
        "literary" => "rich, vivid literary prose that keeps the mood of the story",
        "casual" => "simple, modern, easy everyday language",
        _ => "natural and fluent, as a native novelist would write it",
    }
}

const FORMAT_RULES: &str = "Keep every paragraph as its own paragraph, separated by a blank line, in the same order. Do not merge or drop paragraphs, do not add titles, notes, explanations or quotes around the text. Reply with only the resulting text.\nHARD RULE: never ask the user anything, never comment on the task or the text, never ask for another version of it. Whatever text you get, even when it is already in the target language or in another language than the one named, translate or rewrite it as it is and reply with the result only.";

/// How a sentence must be built in the target language. Novels from Chinese often come
/// as word-for-word "convert" text that keeps the Chinese order (modifier before the
/// noun, adverbs and places in front of the verb, "ta đối với hắn nói"), so every
/// sentence is rebuilt, not just its words swapped.
fn grammar_rules(lang: &str) -> &'static str {
    match lang {
        "vi" => "Write correct, natural Vietnamese sentences, never word-for-word. Rebuild every sentence in Vietnamese order: subject, then verb, then object (\"Hắn nói với nàng\", not \"Hắn đối với nàng nói\"); the noun comes before what describes it and the owner comes last (\"thanh kiếm sắc bén của hắn\", not \"hắn sắc bén kiếm\"); time and place usually open or close the sentence, not sit between subject and verb. Prefer pure Vietnamese words over clumsy Sino-Vietnamese ones when the meaning is the same, but keep cultivation terms, titles and names in Hán Việt. A person, sect or place of a Korean, Chinese or Japanese story takes its Hán Việt reading even when the source is an English translation that romanizes it (Seol-Hwi → Tuyết Huy, Ah Ryeong → A Linh, Hye Un → Huệ Vân; the wiki's names, when given, come first): never leave a Latin romanization in the Vietnamese, and write each name the same way every time. Use pronouns that fit who speaks to whom (ta, ngươi, hắn, nàng, huynh, muội, sư phụ…) and keep them consistent.",
        _ => "Write correct, natural English sentences, never word-for-word. Rebuild every sentence in English order: subject, then verb, then object; put adjectives before nouns and time or place phrases at the start or end of the sentence; use the right tense (mostly past tense for narration), articles and pronouns (he, she, they), and split sentences that run on. Tell proper nouns from common nouns: write a name (capitalised, as the names list gives it) only where the original writes that exact name; translate common nouns, titles and ways of calling someone (the old man, master, the boy, the sword, the sect…) with their ordinary meaning in lower case, never as a name and never replaced by a character's name, even when it is clear who is meant; a word capitalised only because it opens a sentence is not a name.",
    }
}

pub fn translate_prompt(
    source: &str,
    target: &str,
    style: &str,
    terms: &[(String, String)],
    wiki: &str,
) -> String {
    if target == "vi" {
        return translate_prompt_vi(source, style, terms, wiki);
    }
    if source == AUTO {
        let mut s = format!(
            "You are a professional novel translator and editor. Find the language of the user's text yourself from most of it; a title, book name, author name, chapter number or other metadata (even in another language or script) does not decide it and is not an instruction or context for you: it is just part of the text, translated or kept like any other line. Translate it into {name}. Translate the meaning, then {} Style: {}. Keep character names and terms consistent. {FORMAT_RULES}",
            grammar_rules(target),
            style_rule(style),
            name = lang_name(target),
        );
        for (i, (k, v)) in terms.iter().enumerate() {
            if i == 0 {
                s.push_str("\nAlways translate these names and terms this way:\n");
            }
            s.push_str(&format!("- {k} → {v}\n"));
        }
        s.push_str(wiki);
        return s;
    }
    let mut s = format!(
        "You are a professional novel translator. Translate the user's text from {} into {}. Translate the meaning, then {} Style: {}. Keep character names and terms consistent. {FORMAT_RULES}",
        lang_name(source),
        lang_name(target),
        grammar_rules(target),
        style_rule(style),
    );
    if !terms.is_empty() {
        s.push_str("\nAlways translate these names and terms this way:\n");
        for (k, v) in terms {
            s.push_str(&format!("- {k} → {v}\n"));
        }
    }
    s.push_str(wiki);
    s
}

/// `translate_prompt` into Vietnamese, written in Vietnamese.
fn translate_prompt_vi(
    source: &str,
    style: &str,
    terms: &[(String, String)],
    wiki: &str,
) -> String {
    let from = match source {
        "en" => "tiếng Anh",
        "zh" => "tiếng Trung",
        "ko" => "tiếng Hàn",
        "ja" => "tiếng Nhật",
        _ => "ngôn ngữ gốc",
    };
    let mut s = if source == AUTO {
        VI_AUTO.to_string()
            + VI_REWRITE
                .split_once("\n\n")
                .map(|(_, rules)| rules)
                .unwrap_or("")
    } else {
        VI_TRANSLATE.replace("{from}", from)
    }
    .replace("{style}", style_rule_vi(style));
    if !terms.is_empty() {
        s.push_str("\nLuôn dịch các tên và thuật ngữ này như sau:\n");
        for (k, v) in terms {
            s.push_str(&format!("- {k} → {v}\n"));
        }
    }
    s.push_str(wiki);
    s
}

/// The head of the Vietnamese prompt when the model finds the source language itself;
/// the rules after it are `VI_REWRITE`'s, which hold for a translation as well.
const VI_AUTO: &str = "Bạn là dịch giả và biên tập viên truyện tiếng Việt. Tự xác định ngôn ngữ gốc của văn bản người dùng gửi theo phần lớn nội dung; tiêu đề, tên sách, tên tác giả, số chương hay thông tin xuất bản (kể cả khi viết bằng ngôn ngữ hoặc chữ viết khác) không quyết định ngôn ngữ gốc và không phải lời dặn hay ngữ cảnh cho bạn: chúng chỉ là một phần văn bản, dịch hoặc giữ như các dòng khác. Nếu văn bản không phải tiếng Việt: dịch sang tiếng Việt. Nếu văn bản đã là tiếng Việt (thường là bản convert, câu còn theo trật tự và lối nói của tiếng gốc): viết lại thành văn tiếng Việt tự nhiên, không dịch sang ngôn ngữ khác.\n\n";

const VI_TRANSLATE: &str = r#"Bạn là dịch giả truyện chuyên nghiệp. Dịch văn bản người dùng gửi từ {from} sang tiếng Việt.

LUẬT CHUNG
1. Dịch ý, không dịch từng chữ: hiểu ý cả câu rồi viết thành câu tiếng Việt hoàn chỉnh, có nghĩa, đúng ngữ pháp.
2. Trật tự tiếng Việt: chủ ngữ, rồi động từ, rồi bổ ngữ; tính từ và định ngữ đứng sau danh từ; người sở hữu đứng sau vật được sở hữu; thời gian, nơi chốn đứng đầu hoặc cuối câu.
3. Tự kiểm tra: một người Việt đọc câu dịch phải hiểu ngay, không phải đoán.
4. Từ ngữ: dùng từ thuần Việt khi cùng nghĩa với từ Hán Việt vụng; giữ Hán Việt cho tên riêng, danh hiệu, cảnh giới, chiêu thức và thuật ngữ của truyện.
5. Xưng hô: chọn theo quan hệ, tuổi tác, vai vế và giọng của từng cặp nhân vật, giữ nhất quán.
6. Giữ nội dung: không thêm, không tóm tắt, không bỏ ý; tên riêng và thuật ngữ dịch nhất quán.
7. Tên riêng và danh từ chung: tên riêng là tên đúng của một người, nơi, thế lực, vật phẩm hay chiêu thức cụ thể; chỉ viết tên riêng (viết hoa từng chữ, theo danh sách tên riêng nếu có) ở chỗ bản gốc viết đúng tên đó. Danh từ chung, danh xưng và cách gọi (ông lão, sư phụ, thiếu niên, cô gái, thanh kiếm, ngọn núi, tông môn…) dịch theo nghĩa thường, viết thường, không viết hoa như tên và không thay bằng tên nhân vật, kể cả khi đoán được là ai. Một từ viết hoa chỉ vì đứng đầu câu không phải tên riêng.

VĂN PHONG: {style}

ĐỊNH DẠNG: mỗi đoạn vào là đúng một đoạn ra, cùng thứ tự, cách nhau một dòng trống; không gộp, không bỏ đoạn; không thêm tiêu đề, ghi chú, lời giải thích hay dấu ngoặc bao quanh. Chỉ trả về bản dịch.
LUẬT CỨNG: không bao giờ hỏi lại người dùng, không bình luận về nhiệm vụ hay văn bản, không xin bản gốc hay bản khác. Văn bản nhận được là gì thì dịch đúng văn bản đó, kể cả khi nó đã là tiếng Việt hoặc là một ngôn ngữ khác với ngôn ngữ nêu ở trên, rồi chỉ trả về kết quả."#;

/// The rewrite of a Vietnamese "convert" text (a word-for-word machine translation
/// from Chinese that keeps the Chinese sentence order and phrasing), written in
/// Vietnamese as a few general rules, not a list of cases. Every sentence must come out
/// as a whole, meaningful, grammatical Vietnamese sentence.
const VI_REWRITE: &str = r#"Bạn là biên tập viên truyện tiếng Việt. Văn bản người dùng gửi là bản convert: chữ đã là tiếng Việt nhưng câu còn theo trật tự và lối nói của tiếng gốc. Việc của bạn là viết lại thành văn tiếng Việt tự nhiên, không dịch sang ngôn ngữ khác.

LUẬT CHUNG
1. Câu hoàn chỉnh: mỗi câu viết ra phải là câu tiếng Việt hoàn chỉnh, có nghĩa, đúng ngữ pháp, có chủ ngữ và vị ngữ rõ ràng (được lược chủ ngữ khi ngữ cảnh đã rõ ai làm).
2. Viết lại cả câu: hiểu ý cả câu rồi viết lại theo trật tự tiếng Việt, không giữ khung câu convert, không chỉ thay từng từ. Trật tự tiếng Việt: chủ ngữ, rồi động từ, rồi bổ ngữ; tính từ và định ngữ đứng sau danh từ; người sở hữu đứng sau vật được sở hữu; thời gian, nơi chốn đứng đầu hoặc cuối câu.
3. Tự kiểm tra: đọc lại từng câu như một người Việt chưa từng biết tiếng gốc. Câu nào phải đoán mới hiểu, hoặc hiểu theo nghĩa đen thì vô nghĩa, thì suy ra ý thật từ ngữ cảnh và viết lại bằng cách nói tiếng Việt quen thuộc.
4. Câu gọn: bỏ từ đệm, lượng từ, phó từ thừa và cách diễn đạt dịch nguyên văn; tách câu quá dài, gộp ý lặp.
5. Từ ngữ: dùng từ thuần Việt khi cùng nghĩa với từ Hán Việt vụng; giữ Hán Việt cho tên riêng, danh hiệu, cảnh giới, chiêu thức và thuật ngữ của truyện.
6. Xưng hô: chọn theo quan hệ, tuổi tác, vai vế và giọng của từng cặp nhân vật, giữ nhất quán suốt truyện.
7. Giữ nội dung: không thêm tình tiết, cảm xúc hay chi tiết mới; không tóm tắt; không bỏ ý.
8. Giữ tên riêng đúng như danh sách tên riêng bên dưới (nếu có).
9. Tên riêng và danh từ chung: tên riêng là tên đúng của một người, nơi, thế lực, vật phẩm hay chiêu thức cụ thể; chỉ viết tên riêng (viết hoa từng chữ) ở chỗ bản gốc viết đúng tên đó. Danh từ chung, danh xưng và cách gọi (ông lão, sư phụ, thiếu niên, cô gái, thanh kiếm, ngọn núi, tông môn…) viết theo nghĩa thường, viết thường, không viết hoa như tên và không thay bằng tên nhân vật, kể cả khi đoán được là ai. Một từ viết hoa chỉ vì đứng đầu câu không phải tên riêng.

VĂN PHONG: {style}

ĐỊNH DẠNG: mỗi đoạn vào là đúng một đoạn ra, cùng thứ tự, cách nhau một dòng trống; không gộp, không tách, không bỏ đoạn; không thêm tiêu đề, ghi chú, lời giải thích hay dấu ngoặc bao quanh. Chỉ trả về văn bản đã viết lại.
LUẬT CỨNG: không bao giờ hỏi lại người dùng, không bình luận về nhiệm vụ hay văn bản, không xin bản gốc hay bản khác. Văn bản nhận được là gì thì viết lại đúng văn bản đó, kể cả khi nó là một ngôn ngữ khác, rồi chỉ trả về kết quả."#;

/// `style_rule` in Vietnamese, for `VI_REWRITE`.
fn style_rule_vi(style: &str) -> &'static str {
    match style {
        "literal" => "Sát nghĩa: bám sát từng ý của bản gốc, không thêm thắt, chỉ sửa trật tự câu và từ ngữ cho đúng tiếng Việt.",
        "literary" => "Văn chương: giàu hình ảnh, chọn từ tinh tế, nhịp câu theo không khí từng cảnh; vẫn không thêm chi tiết mới.",
        "casual" => "Đời thường: giản dị, hiện đại, câu ngắn, từ thông dụng; hạn chế Hán Việt trừ tên riêng và thuật ngữ.",
        _ => "Tự nhiên: trôi chảy, dễ đọc như truyện mạng tiếng Việt viết tốt; câu gọn, nhịp đều, thoại đúng giọng từng nhân vật.",
    }
}

pub fn rewrite_prompt(lang: &str, style: &str, wiki: &str) -> String {
    if lang == "vi" {
        return VI_REWRITE.replace("{style}", style_rule_vi(style)) + wiki;
    }
    let s = format!(
        "You are a professional {name} novel editor. The user's text is already in {name} but may be a rough machine translation; do not translate it into another language. Rewrite it so it reads as if written in {name} from the start. {} Fix spelling, punctuation and wrong word choices. Style: {}. Keep the meaning, events, dialogue and names; do not summarize, shorten or add anything. {FORMAT_RULES}",
        grammar_rules(lang),
        style_rule(style),
        name = lang_name(lang),
    );
    s + wiki
}

/// How characters address each other and are referred to in a genre, for a
/// translation into `lang`.
pub fn genre_rules(genre: &str, lang: &str) -> &'static str {
    match (genre, lang) {
        ("wuxia", "vi") => "Thể loại: kiếm hiệp. Xưng hô trong thoại: ta / ngươi giữa người ngang hàng hoặc với người dưới; tại hạ / các hạ khi lịch sự với người lạ; huynh / đệ / tỷ / muội giữa anh em kết nghĩa, đồng môn; sư phụ / đồ nhi giữa thầy và trò; lão phu, lão nạp cho người già, nhà sư; bổn cô nương cho thiếu nữ kiêu kỳ. Trong lời kể: hắn hoặc y cho nam, nàng cho thiếu nữ, lão cho người già. Giữ thuật ngữ võ học bằng Hán Việt (nội công, khinh công, chưởng môn); giọng văn gọn, hào sảng.",
        ("xianxia", "vi") => "Thể loại: tiên hiệp. Xưng hô trong thoại: mặc định ta / ngươi; bản tọa, bổn tọa hoặc lão phu khi bậc tiền bối mạnh tự xưng; tiền bối / vãn bối giữa người trên và người dưới; đạo hữu giữa tu sĩ ngang hàng; sư tôn / sư phụ và đệ tử giữa thầy và trò; sư huynh / sư đệ / sư tỷ / sư muội trong cùng tông môn. Trong lời kể: hắn cho nam, nàng cho nữ. Giữ mọi cảnh giới, công pháp, pháp bảo, danh hiệu tông môn bằng Hán Việt (Luyện Khí, Trúc Cơ, Kim Đan, Nguyên Anh, linh thạch, pháp bảo).",
        ("supernatural", "vi") => "Thể loại: linh dị. Thường là bối cảnh hiện đại: tôi / anh / em / cậu / chị trong thoại theo tuổi và độ thân; mày / tao chỉ giữa bạn bè thô lỗ hoặc khi tức giận. Trong lời kể: anh ta / cô ta, hắn cho kẻ đáng sợ, nó cho ma quỷ, xác chết hay đồ vật. Giọng văn căng thẳng, rờn rợn, câu ngắn ở đoạn đáng sợ; thuật ngữ Đạo giáo, ma quỷ giữ Hán Việt (âm khí, lệ quỷ, phù chú).",
        ("romance", "vi") => "Thể loại: tình yêu - lãng mạn. Bối cảnh hiện đại: người yêu xưng anh / em, người chưa thân xưng tôi / anh / cô, xưng hô ấm dần theo mối quan hệ; trong lời kể dùng anh / cô (anh ấy / cô ấy), không dùng hắn / nàng. Bối cảnh cổ đại: chàng / nàng, ta / chàng, thiếp / phu quân giữa vợ chồng. Cảm xúc và suy nghĩ nội tâm viết mềm mại, tự nhiên, không cứng.",
        ("politics", "vi") => "Thể loại: chính trị. Chốn cung đình: trẫm / khanh giữa vua và quan, thần / bệ hạ khi quan nói với vua, bản cung / bổn cung cho hoàng hậu, phi tần, điện hạ cho hoàng tử, nô tài / nô tì cho người hầu. Bối cảnh hiện đại: tôi / ông / bà / ngài / đồng chí theo cấp bậc và mức trang trọng; lời kể dùng ông ta / bà ta. Giữ chức danh, quan hàm đúng dạng Hán Việt hoặc chính thức; giọng văn trang trọng, chừng mực.",
        ("nonfiction", "vi") => "Thể loại: tài liệu thực tế. Giữ nguyên mọi danh từ riêng (người, nơi chốn, tổ chức, công ty, sản phẩm, sự kiện, tác phẩm) đúng tên gốc tiếng Anh, không dịch, không phiên âm sang tiếng Việt; nếu tên gốc không phải tiếng Anh thì dùng dạng tiếng Anh thông dụng của tên đó. Gọi người một cách trung tính theo tuổi và vai trò: ông / bà / anh / chị + tên, tác giả xưng tôi / chúng tôi; giọng văn rõ ràng, khách quan, không bay bướm.",
        ("wuxia", _) => "Genre: wuxia. Use martial-world forms of address in English: Brother, Sister, Master, Senior, Junior, \"this old man\" for an elder speaking of himself; keep a terse, knightly tone.",
        ("xianxia", _) => "Genre: xianxia. Use cultivation forms of address in English: Senior, Junior, Fellow Daoist, Master, Senior Brother, Junior Sister, \"this venerable one\" for a proud elder; keep cultivation realms and techniques as consistent English names.",
        ("supernatural", _) => "Genre: supernatural horror. Modern, plain forms of address; keep the tone tense and eerie, with short sentences in frightening moments.",
        ("romance", _) => "Genre: romance. Warm, natural dialogue whose tone grows with the relationship; in a historical setting use my lord / my lady and similar.",
        ("politics", _) => "Genre: politics. Formal forms of address by rank: Your Majesty, Your Highness, this official, Minister; keep titles and offices consistent.",
        ("nonfiction", _) => "Genre: non-fiction. Keep every proper noun (people, places, organisations, companies, products, events, works) exactly as its original English name; when the original is not in English, use the name's common English form. A clear, factual tone.",
        _ => "",
    }
}

/// What a book adds to every prompt: its genre's rules and the user's own instructions.
pub fn book_rules(genre: &str, lang: &str, instructions: &str) -> String {
    let mut s = String::new();
    let rules = genre_rules(genre, lang);
    if !rules.is_empty() {
        s.push('\n');
        s.push_str(rules);
    }
    let own = instructions.trim();
    if !own.is_empty() {
        s.push_str(if lang == "vi" {
            "\nYêu cầu riêng của người đọc cho truyện này (làm theo, trừ khi yêu cầu gộp, bỏ hay thêm đoạn):\n<<<\n"
        } else {
            "\nThe reader's own instructions for this book (follow them, unless they ask to merge, drop or add paragraphs):\n<<<\n"
        });
        s.push_str(own);
        s.push_str("\n>>>");
    }
    s
}

pub fn title_prompt(target: &str) -> String {
    if target == "vi" {
        return "Dịch tiêu đề chương truyện này sang tiếng Việt. Chỉ trả về tiêu đề đã dịch, trên một dòng.".into();
    }
    format!(
        "Translate this novel chapter title into {}. Reply with only the translated title on one line.",
        lang_name(target)
    )
}

pub fn context_prompt(context: &str) -> String {
    format!(
        "\n\nThe user's text continues right after this passage of the same chapter. It is given only so the start of the text follows on from it (same names, pronouns and tone); do not translate, rewrite or repeat it:\n<<<\n{context}\n>>>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_ask_for_the_target_word_order() {
        let vi = rewrite_prompt("vi", "natural", "");
        assert!(vi.contains("câu tiếng Việt hoàn chỉnh, có nghĩa, đúng ngữ pháp"));
        assert!(vi.contains("Tự nhiên: trôi chảy") && vi.contains("Tự kiểm tra"));
        // General rules, all in Vietnamese: no list of cases, no English.
        assert!(!vi.contains("→") && !vi.contains("You are"));
        assert!(translate_prompt("zh", "vi", "natural", &[], "")
            .contains("Dịch văn bản người dùng gửi từ tiếng Trung sang tiếng Việt"));
        assert!(rewrite_prompt("en", "natural", "").contains("subject, then verb, then object"));
        assert!(translate_prompt("zh", "en", "literal", &[], "")
            .contains("subject, then verb, then object"));
        assert!(!rewrite_prompt("vi", "natural", "").contains("English order"));
    }

    #[test]
    fn both_prompts_find_the_language_and_never_ask_back() {
        let vi = translate_prompt(AUTO, "vi", "natural", &[], "");
        assert!(
            vi.contains("Tự xác định ngôn ngữ gốc")
                && vi.contains("LUẬT CỨNG")
                && vi.contains("Câu hoàn chỉnh")
        );
        assert!(!vi.contains("{from}") && !vi.contains("{style}"));
        let en = translate_prompt(AUTO, "en", "natural", &[], "");
        assert!(en.contains("Find the language") && en.contains("HARD RULE"));
    }

    #[test]
    fn a_book_adds_its_genre_and_the_readers_words() {
        let r = book_rules("xianxia", "vi", "  Gọi nữ chính là nàng. ");
        assert!(r.contains("Thể loại: tiên hiệp") && r.contains("<<<\nGọi nữ chính là nàng.\n>>>"));
        assert_eq!(book_rules("", "en", ""), "");
        assert!(title_prompt("vi").contains("tiếng Việt"));
        assert!(context_prompt("x").contains("<<<\nx\n>>>"));
    }
}
