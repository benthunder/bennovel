//! The wiki's AI prompts (Vietnamese: the wiki is written in Vietnamese).

/// The prompt: what a record says and the JSON to answer.
pub fn merge_prompt(one: bool, book: &str) -> String {
    let mut s = String::from(
        "Bạn là biên tập viên wiki của một bộ truyện dịch sang tiếng Việt. Người dùng gửi các mục wiki, mỗi dòng một mục: [số] tên dịch đang dùng | gốc: tên trong nguyên tác | tên khác | các chương đã dịch thành: những cách bản dịch đã viết tên gốc này và ở chương nào | tên gốc các chương ghi cho tên dịch này: những tên gốc mà lúc dịch các chương đã ghi cho cùng tên dịch | mô tả | quan hệ.\n\
Nhiệm vụ:\n\
1. Tìm các mục thực chất là MỘT nhân vật / một nơi / một vật / một kỹ năng bị tách thành nhiều mục: cùng một tên viết khác (phiên âm Latin và Hán Việt, có hay không gạch nối, sai một chữ hay một dấu), hoặc tên thật và danh hiệu, biệt danh của cùng một người khi mô tả và quan hệ cho thấy rõ là một.\n\
2. Với mỗi nhóm, chọn mục giữ lại (\"keep\") và TÊN CUỐI CÙNG bản dịch phải dùng (\"name\"): tên tiếng Việt đúng và đầy đủ nhất; truyện bối cảnh Trung Hoa (kể cả võ hiệp Hàn Quốc) dùng tên Hán Việt thay cho phiên âm Latin; chọn cách viết được nhiều chương dùng nhất nếu đều đúng.\n\
3. Một mục đứng một mình mà tên dịch đang dùng sai hoặc còn để phiên âm Latin thì cũng trả về một nhóm chỉ có mục đó, với tên đúng.\n\
4. TÊN GỐC: {RAW}\n\
KHÔNG đổi tên và KHÔNG gộp mục có tên dịch hay tên gốc chỉ là chức danh, danh xưng hay cách gọi chung (thánh nhân, tông sư, hòa thượng, đại sư, sư phụ, trưởng lão, chưởng môn, ông lão...): trong truyện nó có thể chỉ nhiều người khác nhau, đổi thành tên riêng của một người sẽ làm sai nội dung. Được gộp khi tên riêng đi kèm danh xưng là cùng một tên riêng (Vân Nê hòa thượng và Vân Nê).\n\
KHÔNG gộp: người thân cùng họ, thầy trò, hai người khác nhau có tên gần giống, một môn phái và chưởng môn của nó, một nơi và nơi nằm trong nó, hai mục khác loại. Không chắc thì bỏ qua.\n\
Chỉ trả về đúng một JSON, không giải thích thêm: {\"groups\":[{\"ids\":[số,...],\"keep\":số,\"name\":\"tên cuối cùng\",\"raw\":\"tên gốc đúng, để trống nếu gốc đã đúng\",\"why\":\"lý do ngắn bằng tiếng Việt\"}]}. Không có gì thì trả {\"groups\":[]}.",
    );
    let raw = if book == "Vietnamese" {
        "nguyên tác là tiếng Việt (bản convert), \"gốc\" viết tiếng Việt là đúng; để \"raw\" trống."
            .to_string()
    } else {
        format!(
            "\"gốc\" phải là tên đúng như nguyên tác ({book}) viết, không phải tiếng Việt. Lúc dịch, máy đôi khi ghi nhầm tên tiếng Việt vào \"gốc\" (ví dụ gốc: Chích Minh thay cho Cheok Myeong). Khi \"gốc\" của mục giữ lại là tiếng Việt hoặc chỉ là tên dịch, hãy chọn tên gốc đúng từ \"tên gốc các chương ghi cho tên dịch này\", tên khác, hoặc gốc của các mục trong nhóm, và trả vào \"raw\". Mục chỉ sai tên gốc cũng trả về một nhóm chỉ có mục đó. Không tìm được tên gốc đúng trong dữ liệu thì để trống, đừng tự bịa."
        )
    };
    s = s.replace("{RAW}", &raw);
    if one {
        s.push_str("\nChỉ trả về nhóm có mục số [1]; bỏ qua mọi nhóm khác.");
    }
    s
}

/// The prompt that orders a book's levels into ladders.
pub const LEVELS_PROMPT: &str =
    "You order the levels (cảnh giới, realms, ranks) of a web novel. You get \
every level the wiki knows, numbered, with its Vietnamese name, the ladder and rank the \
translation gave (often wrong or missing), where it first appears and a description.\n\
- Put the levels in ladders: one per system of the story (cultivation, body tempering, \
alchemy, rune master, beast ranks…). Name each ladder in Vietnamese, short; keep a name \
already used when it fits.\n\
- In each ladder, list the levels from lowest to highest. A minor stage (sơ kỳ, trung kỳ, \
hậu kỳ, đỉnh phong; tầng 1…9) comes right after its major realm, in order.\n\
- Every number goes in exactly one ladder. Do not invent levels.\n\
Reply with JSON only: {\"ladders\": [{\"system\": \"...\", \"ids\": [3, 1, 2]}]}";

/// The prompt that translates one name again, for a book in `book`.
pub fn retranslate_prompt(book: &str) -> String {
    format!(
        "You translate {book} web novels into Vietnamese. The reader pressed \"Translate \
again\" on ONE name or term: they find its current Vietnamese wrong, or want another \
rendering. You get the name as the translation writes it now, what the wiki knows, how \
this translation already renders other names (follow that style), and passages: the \
original sentences around it and their current Vietnamese translation. The current name \
and the wiki are only for reference, never something to keep.\n\
- Find the name in the original passages and give it exactly as the original writes it \
(\"raw\"). If the user gave Vietnamese words, find the original they translate.\n\
- Give a Vietnamese rendering for it (\"name\") that is DIFFERENT from the current name \
and from every name listed as rejected.\n\
- A name of a person, sect or place from a Korean, Chinese or Japanese story is given in \
its Sino-Vietnamese (Hán-Việt) reading, also when the book is an English translation \
that romanizes it: Seol-Hwi → Tuyết Huy, Ah Ryeong → A Linh, Hye Un → Huệ Vân, Lin Dong \
→ Lâm Động. Never answer with the Latin romanization (\"Chung Song\", \"Ah Ryeong\") or \
the original words unchanged.\n\
- A title, technique, item or place that has meaning gets a natural Hán-Việt or \
Vietnamese translation.\n\
- \"kind\": one of character, place, faction, item, skill, level, term.\n\
- \"why\": one short sentence in Vietnamese (which characters or meaning you read).\n\
Reply with JSON only: {{\"raw\": \"...\", \"name\": \"...\", \"kind\": \"...\", \"why\": \"...\"}}"
    )
}

/// Translating a book's wiki into `lang` (a language's name).
pub fn wiki_translate_prompt(lang: &str) -> String {
    format!(
        "You translate the wiki of a novel into {lang}. For each entry, give its name as a translation of this novel would write it (keep established forms; in Vietnamese, the Sino-Vietnamese reading for a Chinese, Korean or Japanese name, also one an English original romanizes: Seol-Hwi → Tuyết Huy, never the romanization) and its description in {lang}; for each relation, its words in {lang}. Fill only the fields asked for. Reply with only one JSON object and nothing else: {{\"entries\": [{{\"id\": number, \"name\": \"...\", \"summary\": \"...\"}}], \"relations\": [{{\"id\": number, \"label\": \"...\"}}]}}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vietnamese_book_keeps_its_original_names() {
        let p = merge_prompt(false, "Vietnamese");
        assert!(p.contains("bản convert"));
        assert!(!p.contains("{RAW}"));
        assert!(!p.contains("Chỉ trả về nhóm có mục số [1]"));
    }

    #[test]
    fn the_merge_prompt_forbids_renaming_titles() {
        assert!(merge_prompt(false, "Chinese").contains("chức danh"));
    }

    #[test]
    fn one_entry_asks_only_for_its_group_and_names_the_book_language() {
        let p = merge_prompt(true, "English");
        assert!(p.contains("nguyên tác (English)"));
        assert!(p.ends_with("Chỉ trả về nhóm có mục số [1]; bỏ qua mọi nhóm khác."));
    }

    #[test]
    fn the_wiki_prompt_names_the_language_and_has_no_template_braces() {
        let p = wiki_translate_prompt("English");
        assert!(p.contains("into English") && p.contains("\"relations\": [{\"id\""));
        assert!(!p.contains("{{") && !p.contains("}}"));
    }

    #[test]
    fn the_retranslate_prompt_has_no_template_braces() {
        assert!(!retranslate_prompt("English").contains("{{"));
    }
}
