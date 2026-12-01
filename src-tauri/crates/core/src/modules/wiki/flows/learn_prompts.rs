//! The prompts and tool schemas the wiki is learnt with: from a chapter on its own,
//! or alongside a translation's part.

use crate::modules::wiki::entry_kind::KINDS;
use crate::modules::wiki::relation_kind::REL_TYPES;
use crate::shared::lang_name;
use serde_json::{json, Value};

/// What each kind code means, for the JSON and tool parts of a Vietnamese prompt.
const KINDS_VI: &str = "character (nhân vật), place (địa danh), faction (thế lực, tông môn, gia tộc), item (vật phẩm), level (cảnh giới, cấp bậc), skill (công pháp, chiêu thức), term (thuật ngữ), other (khác)";

/// What each relation code means, for a Vietnamese prompt.
const RELS_VI: &str = "master_of (là sư phụ của), disciple_of (là đệ tử của), parent_of (là cha mẹ của), child_of (là con của), sibling_of (là anh chị em của), spouse_of (là vợ / chồng của), lover_of (là người yêu của), friend_of (là bạn của), enemy_of (là kẻ thù của), member_of (là thành viên của), leader_of (đứng đầu), located_in (nằm trong, cho địa danh hay thế lực nằm trong nơi lớn hơn), owns (sở hữu), has_level (cảnh giới / cấp bậc hiện tại của nhân vật), has_skill (công pháp, chiêu thức nhân vật biết), equivalent_to (cảnh giới tương đương với cảnh giới ở thang cấp bậc khác)";

/// What `Meta` holds, for the JSON part of a prompt (`full`: with the profile and the
/// skill's grade, for learning a chapter on its own; a translation's part gets the
/// short one so the translation keeps the model's attention).
fn meta_doc(vi: bool, full: bool) -> &'static str {
    match (vi, full) {
        (true, true) => META_VI,
        (false, true) => META_EN,
        (true, false) => META_VI_PART,
        (false, false) => META_EN_PART,
    }
}

const META_VI_PART: &str = "{\"system\": tên thang cấp bậc (chỉ cho level, ví dụ hệ tu luyện), \"level\": cảnh giới hiện tại (chỉ cho character), \"stage\": bậc nhỏ trong cảnh giới (sơ kỳ 1, trung kỳ 2, hậu kỳ 3, đại viên mãn 4), \"stage_name\": tên bậc nhỏ}, bỏ trống khi không rõ";

const META_EN_PART: &str = "{\"system\": the ladder's name (level only, e.g. the cultivation system), \"level\": current level (character only), \"stage\": step inside the level (early 1, middle 2, late 3, peak 4), \"stage_name\": that step's name}, left out when unknown";

const META_VI: &str = "{\"system\": tên thang cấp bậc (chỉ cho level, ví dụ hệ tu luyện), \"level\": cảnh giới hiện tại (chỉ cho character), \"stage\": bậc nhỏ trong cảnh giới (sơ kỳ 1, trung kỳ 2, hậu kỳ 3, đại viên mãn 4), \"stage_name\": tên bậc nhỏ, \"personality\": tính cách (chỉ cho character), \"age\": tuổi tác (chỉ cho character, ví dụ 15 tuổi, thiếu niên), \"origin\": xuất thân (chỉ cho character: gia tộc, quê quán, thân phận), \"abilities\": kỹ năng, sở trường (chỉ cho character), \"grade\": đẳng cấp của công pháp như truyện xếp hạng (chỉ cho skill, ví dụ Thiên giai, Huyền cấp thượng phẩm), \"difficulty\": độ khó tu luyện hay sử dụng (chỉ cho skill)}, mỗi mục hồ sơ một hai câu tiếng Việt, gồm cả điều đã biết trước đó; bỏ trống khi không rõ";

const META_EN: &str = "{\"system\": the ladder's name (level only, e.g. the cultivation system), \"level\": current level (character only), \"stage\": step inside the level (early 1, middle 2, late 3, peak 4), \"stage_name\": that step's name, \"personality\": personality (character only), \"age\": age (character only, e.g. 15, a teenager), \"origin\": background (character only: family, home, standing), \"abilities\": skills and strengths (character only), \"grade\": the technique's grade as the story ranks them (skill only), \"difficulty\": how hard it is to learn or use (skill only)}, each profile field one or two sentences, earlier facts included; left out when unknown";

fn meta_schema(vi: bool, full: bool) -> Value {
    let t = |v: &str, e: &str| if vi { v.to_string() } else { e.to_string() };
    let mut schema = json!({
        "type": "object",
        "description": t("Chỉ cho level và character; bỏ trống khi không rõ.", "Only for a level or a character; left out when unknown."),
        "properties": {
            "system": { "type": "string", "description": t("Level: tên thang cấp bậc mà cảnh giới thuộc về (một truyện có thể có nhiều thang).", "Level: the ladder it belongs to (a story can have several).") },
            "level": { "type": "string", "description": t("Character: tên cảnh giới hiện tại, đúng như văn bản gốc viết.", "Character: its current level, as the original writes it.") },
            "stage": { "type": "integer", "description": t("Bậc nhỏ trong cảnh giới: sơ kỳ 1, trung kỳ 2, hậu kỳ 3, đại viên mãn 4.", "Step inside the level: early 1, middle 2, late 3, peak 4.") },
            "stage_name": { "type": "string", "description": t("Tên bậc nhỏ như văn bản viết.", "That step's name as the text writes it.") },
            "personality": { "type": "string", "description": t("Character: tính cách, một hai câu tiếng Việt.", "Character: its personality, one or two sentences.") },
            "age": { "type": "string", "description": t("Character: tuổi tác, ngắn gọn (15 tuổi, thiếu niên, lão giả trăm tuổi).", "Character: its age, short (15, a teenager, a hundred-year-old elder).") },
            "origin": { "type": "string", "description": t("Character: xuất thân (gia tộc, quê quán, thân phận), một hai câu tiếng Việt.", "Character: its background (family, home, standing), one or two sentences.") },
            "abilities": { "type": "string", "description": t("Character: kỹ năng, sở trường, năng lực đặc biệt, một hai câu tiếng Việt; công pháp có tên thì ghi thêm thành mục skill và quan hệ has_skill.", "Character: its skills, strengths and special powers, one or two sentences; a named technique is also its own skill entry with a has_skill relation.") },
            "grade": { "type": "string", "description": t("Skill: đẳng cấp của công pháp như truyện xếp hạng (Thiên giai, Địa giai, Huyền cấp thượng phẩm…), ngắn gọn.", "Skill: its grade as the story ranks techniques, short.") },
            "difficulty": { "type": "string", "description": t("Skill: độ khó tu luyện hay sử dụng, điều kiện, cái giá phải trả; một câu tiếng Việt.", "Skill: how hard it is to learn or use, what it needs or costs; one sentence.") }
        }
    });
    if !full {
        let props = schema["properties"].as_object_mut().expect("properties");
        for k in [
            "personality",
            "age",
            "origin",
            "abilities",
            "grade",
            "difficulty",
        ] {
            props.remove(k);
        }
    }
    schema
}

/// What the `noun` field of an entry asks: whether its name is a proper noun. Only a
/// proper noun is kept; the field makes the AI decide before it writes one.
const NOUN_VI: &str = "proper nếu tên là danh từ riêng (tên riêng của một người, nơi, thế lực, vật, cảnh giới, công pháp cụ thể); common nếu là danh từ chung, đại từ hay cách gọi (đường, núi, kiếm, tên này, hắn, sư phụ, ông lão). Chỉ ghi mục proper; mục common sẽ bị bỏ.";

const NOUN_EN: &str = "proper when the name is a proper noun (the own name of one specific person, place, faction, item, level or technique); common for a common noun, pronoun or way of calling someone (road, mountain, sword, this guy, he, master, the old man). Only record proper ones; a common one is dropped.";

const ID_VI: &str = "Mã #… của mục trong danh sách tên riêng nếu đây đúng là mục đó (kể cả khi văn bản gọi bằng tên riêng khác của nó); để trống nếu là tên mới hoặc không chắc. Hai mục cùng tên dịch là hai mục khác nhau: chọn đúng mã theo tên gốc.";

const ID_EN: &str = "The #… code of the entry in the names list when this is that very entry (also when the text calls it by another proper name of its own); empty for a new name or when unsure. Two entries written the same way are two entries: pick the code by the original name.";

const ALIASES_VI: &str = "Tên riêng khác của cùng người hay vật này trong văn bản gốc (tên tự, biệt hiệu, danh hiệu riêng), viết hoa như tên riêng. Không ghi đại từ, danh từ chung hay cách gọi chung (tên này, hắn, nàng, sư phụ, ông lão, đường).";

const ALIASES_EN: &str = "Other proper names the original uses for this same one (courtesy names, nicknames, titles of its own), capitalised as names. Never a pronoun, a common noun or a generic way of calling someone (this guy, he, she, master, the old man, the road).";

/// The tools a translation or rewrite request offers: `process_content` for the text,
/// `process_wiki` for the facts of the part (the shape `extract_prompt` asks for as JSON,
/// read the same way) and `lookup_wiki` to look up a name the prompt does not list.
pub fn part_tools(lang: &str) -> Value {
    let vi = lang == "vi";
    let l = lang_name(lang);
    let t = |v: &str, e: String| if vi { v.to_string() } else { e };
    let s = |d: String| json!({ "type": "string", "description": d });
    let entry = json!({
        "type": "object",
        "properties": {
            "name": s(t("Tên đúng như văn bản gốc viết.", "The name exactly as the original writes it.".into())),
            "id": s(t(ID_VI, ID_EN.into())),
            "noun": { "type": "string", "enum": ["proper", "common"], "description": t(NOUN_VI, NOUN_EN.into()) },
            "kind": { "type": "string", "enum": KINDS },
            "translated": s(t("Tên dùng trong bản tiếng Việt, viết hoa như tên riêng.", format!("The name as the {l} text writes it, capitalised as a name."))),
            "aliases": { "type": "array", "items": { "type": "string" }, "description": t(ALIASES_VI, ALIASES_EN.into()) },
            "summary": s(t("Tối đa ba câu tiếng Việt.", format!("At most three sentences in {l}."))),
            "rank": { "type": "integer", "description": t("Chỉ cho level: thứ bậc trong thang, 1 là thấp nhất.", "Level only: its place in its ladder, 1 for the lowest.".into()) },
            "meta": meta_schema(vi, false)
        },
        "required": ["name", "noun", "kind"]
    });
    let relation = json!({
        "type": "object",
        "properties": {
            "from": s(t("Tên gốc.", "Original name.".into())),
            "to": s(t("Tên gốc.", "Original name.".into())),
            "relation": s(if vi { format!("Một trong {RELS_VI}; không loại nào hợp thì vài chữ tiếng Việt.") } else { format!("One of {}; else a few words in {l}.", REL_TYPES.join(", ")) }),
            "note": s(t("Hoàn cảnh, một câu tiếng Việt.", format!("The circumstances, one sentence in {l}.")))
        },
        "required": ["from", "to", "relation"]
    });
    let person = json!({
        "type": "object",
        "properties": {
            "name": s(t("Tên gốc của nhân vật.", "Original name of the character.".into())),
            "gender": { "type": "string", "enum": ["male", "female", "unknown"] },
            "age": { "type": "string", "enum": ["child", "teen", "young adult", "adult", "middle-aged", "elder"] }
        },
        "required": ["name"]
    });
    let address = json!({
        "type": "object",
        "properties": {
            "from": s(t("Tên gốc người nói.", "Original name of the speaker.".into())),
            "to": s(t("Tên gốc người nghe.", "Original name of the one spoken to.".into())),
            "self_raw": s(t("Người nói tự xưng thế nào trong văn bản gốc.", "How the speaker calls themself in the original.".into())),
            "calls_raw": s(t("Người nói gọi người nghe thế nào trong văn bản gốc.", "How the speaker calls the other in the original.".into())),
            "self": s(t("Tự xưng trong bản tiếng Việt.", format!("The same in the {l} text."))),
            "calls": s(t("Cách gọi trong bản tiếng Việt.", format!("The same in the {l} text."))),
            "tone": { "type": "string", "enum": ["respectful", "familiar", "intimate", "cold", "hostile", "playful"] }
        },
        "required": ["from", "to"]
    });
    json!([
        {
            "type": "function",
            "function": {
                "name": PART_TEXT,
                "description": t("Nộp văn bản đã viết: mỗi đoạn vào là đúng một phần tử của paragraphs, cùng thứ tự.", "Hand in the written text: one item of paragraphs per paragraph given, in the same order.".into()),
                "parameters": {
                    "type": "object",
                    "properties": { "paragraphs": { "type": "array", "items": { "type": "string" } } },
                    "required": ["paragraphs"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": PART_FACTS,
                "description": t("Ghi các danh từ riêng, quan hệ, nhân vật và cách xưng hô của đoạn này. Không ghi danh từ chung.", "Record the proper nouns, relationships, characters and forms of address of this part. No common nouns.".into()),
                "parameters": {
                    "type": "object",
                    "properties": {
                        "entries": { "type": "array", "items": entry },
                        "relations": { "type": "array", "items": relation },
                        "people": { "type": "array", "items": person },
                        "address": { "type": "array", "items": address }
                    }
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": PART_LOOKUP,
                "description": t("Tra một tên, biệt danh hay cảnh giới trong wiki của truyện khi nó không có trong danh sách tên riêng.", "Look up a name, nickname or level in the book's wiki when the names list does not have it.".into()),
                "parameters": {
                    "type": "object",
                    "properties": { "name": { "type": "string" } },
                    "required": ["name"]
                }
            }
        }
    ])
}

pub const PART_TEXT: &str = "process_content";

pub const PART_FACTS: &str = "process_wiki";

pub const PART_LOOKUP: &str = "lookup_wiki";

/// What a translation or rewrite prompt adds when the request offers `part_tools`:
/// the wiki's rules and how to answer through the tools.
pub fn tool_prompt(lang: &str, genre: &str) -> String {
    if lang == "vi" {
        return format!(
            "\n\nCÁCH TRẢ LỜI: chỉ trả lời bằng tool. Nộp văn bản đã viết qua {PART_TEXT}: mỗi đoạn vào là đúng một phần tử của paragraphs, cùng thứ tự, không thêm gì khác. Cùng lúc đó ghi dữ kiện của đoạn qua {PART_FACTS} (không có gì đáng ghi thì bỏ qua). Nếu đoạn có một tên không nằm trong danh sách tên riêng mà bạn cần biết là ai để viết đúng, gọi {PART_LOOKUP} trước rồi mới nộp. Không bao giờ trả lời bằng lời, không hỏi lại, không xin văn bản khác: luôn nộp kết quả qua {PART_TEXT}.\n\nGHI WIKI. {}",
            learn_rules(lang, genre, false)
        );
    }
    format!(
        "\n\nHOW TO ANSWER: answer only through the tools. Hand in the text through {PART_TEXT}: one item of paragraphs per paragraph given, in the same order, nothing else. At the same time record the part's facts through {PART_FACTS} (skip it when there is nothing worth keeping). When the part has a name the names list does not have and you need to know who it is to write it right, call {PART_LOOKUP} first, then hand in. Never answer in words, never ask anything back, never ask for another text: always hand in the result through {PART_TEXT}.\n\nKEEP THE WIKI. {}",
        learn_rules(lang, genre, false)
    )
}

/// The tools a chapter learnt on its own is asked with.
pub fn learn_tools(lang: &str) -> Value {
    let vi = lang == "vi";
    let lang = lang_name(lang);
    let t = |v: &str, e: String| if vi { v.to_string() } else { e };
    json!([
        {
            "type": "function",
            "function": {
                "name": "wiki_search",
                "description": t("Tìm mục trong wiki của truyện theo tên, tên gọi khác hoặc mô tả.", "Find entries of this novel's wiki by name, alias or description.".to_string()),
                "parameters": {
                    "type": "object",
                    "properties": { "query": { "type": "string" } },
                    "required": ["query"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "wiki_upsert",
                "description": t("Thêm một mục, hoặc bổ sung thông tin cho mục đã có (khớp theo tên gốc hoặc tên gọi khác).", "Add an entry, or add new facts to an existing one (matched by its original name or an alias).".to_string()),
                "parameters": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "description": t("Tên đúng như văn bản gốc viết.", "The name exactly as written in the original text.".to_string()) },
                        "noun": { "type": "string", "enum": ["proper", "common"], "description": t(NOUN_VI, NOUN_EN.to_string()) },
                        "kind": { "type": "string", "enum": KINDS },
                        "translated": { "type": "string", "description": t("Tên dùng trong bản tiếng Việt.", format!("The name as used in the {lang} translation.")) },
                        "aliases": { "type": "array", "items": { "type": "string" }, "description": t(ALIASES_VI, ALIASES_EN.to_string()) },
                        "summary": { "type": "string", "description": t("Bằng tiếng Việt, tối đa ba câu: người hay vật này là gì, theo những gì đã biết. Viết lại cả tóm tắt, gồm cả thông tin cũ.", format!("In {lang}, at most three sentences: who or what it is, as known so far. Write the whole summary, old facts included.")) },
                        "rank": { "type": "integer", "description": t("Chỉ cho loại level: thứ bậc trong thang cảnh giới hay cấp bậc, 1 là thấp nhất.", "Only for kind level: its place in its ladder of ranks or cultivation realms, 1 for the lowest.".to_string()) },
                        "meta": meta_schema(vi, true)
                    },
                    "required": ["name", "noun", "kind"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "wiki_relate",
                "description": t("Ghi quan hệ giữa hai mục, theo tên gốc.", "Record a relationship between two entries, by their original names.".to_string()),
                "parameters": {
                    "type": "object",
                    "properties": {
                        "from": { "type": "string" },
                        "to": { "type": "string" },
                        "relation": { "type": "string", "description": if vi { format!("`from` là gì của `to`: một trong {RELS_VI}. Chỉ khi không loại nào hợp, viết vài chữ tiếng Việt.") } else { format!("What `from` is to `to`: one of {} (located_in for a place or faction inside a bigger place, has_level for a character's current rank or realm, has_skill for a technique or ability a character knows, equivalent_to for a level matching a level of another ladder). Only when none fits, a few words in {lang}.", REL_TYPES.join(", ")) } },
                        "note": { "type": "string", "description": t("Bằng tiếng Việt, một câu: hoàn cảnh (vì sao có quan hệ này, hai bên gọi nhau thế nào).", format!("In {lang}: the circumstances (how it came about, what one calls the other), one sentence.")) }
                    },
                    "required": ["from", "to", "relation"]
                }
            }
        }
    ])
}

/// The rules for keeping the wiki. `full` (learning a chapter on its own) also asks
/// for the characters' profiles, the skills' grades, matching levels and a faction's
/// leaders; a translation's part does without them, so the translation keeps the
/// model's attention.
const VI_PROFILE: &str = " và hồ sơ vào meta: personality (tính cách), age (tuổi tác), origin (xuất thân), abilities (kỹ năng, sở trường), mỗi mục một hai câu, viết lại cả điều đã biết; summary chỉ là một hai câu giới thiệu nhân vật là ai, không lặp lại hồ sơ. Với công pháp, chiêu thức (skill): summary mô tả nó ra sao, làm được gì; ghi đẳng cấp vào meta.grade và độ khó vào meta.difficulty. Với cảnh giới: khi truyện cho biết một cảnh giới tương đương với cảnh giới ở thang cấp bậc khác (ví dụ tu tiên và luyện thể), ghi quan hệ equivalent_to giữa hai cảnh giới đó. Với thế lực: ghi leader_of từ mỗi người đứng đầu đến thế lực, kể cả người tiền nhiệm và người kế nhiệm khi truyện tiết lộ hay đổi người; note ghi người đó là đời thứ mấy (nếu truyện cho biết) và nắm quyền khi nào.";

const EN_PROFILE: &str = " and its profile in meta: personality, age, origin (background), abilities (skills and strengths), one or two sentences each, earlier facts included; its summary then only says in a sentence or two who it is, without repeating the profile. For a skill, the summary says what it is and does; put its grade in meta.grade and how hard it is in meta.difficulty. For levels, when the story says a level of one ladder matches a level of another, record equivalent_to between them. For a faction, record leader_of from each of its leaders, predecessors and successors included when the story reveals or changes them; the note says which leader in line they are (when the story says) and when they led.";

pub fn learn_rules(lang: &str, genre: &str, full: bool) -> String {
    if lang == "vi" {
        let names = if genre == "nonfiction" {
            " Đây là sách tài liệu thực tế: tên dịch luôn là tên gốc tiếng Anh, không dịch."
        } else {
            ""
        };
        let profile = if full { VI_PROFILE } else { "." };
        return format!(
            "Bạn ghi wiki cho một truyện đang được chuyển sang tiếng Việt. Từ văn bản dưới đây, chỉ ghi các danh từ riêng có vai trò trong truyện: tên riêng của nhân vật, địa danh, thế lực hay tông môn, vật phẩm, cảnh giới hay cấp bậc (kèm số bậc, tên thang cấp bậc và bậc nhỏ trong meta) và công pháp hay chiêu thức có tên. Không ghi danh từ chung hay từ mô tả, dù quan trọng với cảnh truyện: một nơi hay một vật chỉ được ghi khi nó có tên riêng. Tên riêng thường viết hoa; cụm không viết hoa hoặc chỉ là mô tả (người, đồ vật, nơi chốn chung chung) thì không phải tên riêng. Một từ viết hoa chỉ vì đứng đầu câu, hay một danh xưng chung (sư phụ, trưởng lão, ông lão, thiếu niên) thì không phải tên riêng; tên dịch (translated) phải là tên riêng viết hoa từng chữ, không phải từ mô tả. Ghi mỗi tên trọn vẹn, đúng như văn bản gốc viết, không cắt một phần của từ hay tên dài hơn. Danh từ chung, đại từ hay cách gọi (đường, núi, kiếm, tên này, người kia, hắn, nàng, sư phụ, ông lão) không bao giờ được ghi: không thành mục, không thành tên dịch, không thành tên gọi khác. Với mỗi mục, ghi noun là proper khi chắc chắn đó là danh từ riêng, ngược lại là common. Biệt danh hay danh hiệu riêng (viết hoa như tên riêng) của một nhân vật hay nơi đã có tên thì không phải mục mới: ghi vào tên gọi khác (aliases) của mục đó. Với nhân vật, ghi cảnh giới hiện tại vào meta (level, stage){profile} Ghi các quan hệ: giữa nhân vật với nhau, với thế lực, cảnh giới hiện tại, công pháp nhân vật biết, nơi nào nằm trong nơi nào; mỗi quan hệ kèm ghi chú bằng tiếng Việt về hoàn cảnh (vì sao có quan hệ đó, hai bên gọi nhau thế nào). Viết mọi tên dịch, tóm tắt, quan hệ tự do và ghi chú chỉ bằng tiếng Việt, không trộn ngôn ngữ: tên dịch (translated) của người, phái, nơi chốn trong truyện Hàn, Trung, Nhật luôn là âm Hán Việt, kể cả khi bản gốc là tiếng Anh đã phiên âm Latin (Seol-Hwi → Tuyết Huy, Ah Ryeong → A Linh, Hye Un → Huệ Vân), không bao giờ giữ phiên âm Latin; trong tóm tắt và ghi chú cũng gọi các mục bằng tên tiếng Việt đó; quan hệ là một mã trong danh sách hoặc vài chữ tiếng Việt, không bao giờ là chữ tiếng Anh. Ghi hết những gì văn bản cho biết về một mục, kể cả tình tiết về sau (không cần tránh tiết lộ nội dung), và liên kết nó với các mục liên quan; không đoán.{names}"
        );
    }
    let l = lang_name(lang);
    let names = if genre == "nonfiction" {
        " This book is non-fiction: the translated name is always the original English name, never translated.".to_string()
    } else {
        String::new()
    };
    let profile = if full { EN_PROFILE } else { "." };
    format!(
        "You keep the wiki of a novel being translated into {l}. From the chapter below, record only proper nouns that matter to the story: the names of specific characters, places, factions or sects, items, levels (ranks, cultivation realms, each with its rank number, its ladder and stage in meta) and skills (named techniques, martial arts, spells). Never record a common noun or a generic word, however important to the scene (mountain, river, sword, city, sect, spirit energy, núi, sông, kiếm, thành, linh khí, tông môn): a place or thing is kept only under its own name. A word capitalised only because it opens a sentence, or a generic title (master, elder, the old man, the boy), is not a name; the translated name must be a capitalised name, never a description. Write each name whole and exactly as the original text writes it, never a piece of a longer word or name (not a surname cut out of another word). A common noun, pronoun or generic way of calling someone (road, mountain, sword, this guy, he, she, master, the old man, đường, tên này, hắn) is never recorded: not as an entry, not as a translated name, not as an alias. For each entry, set noun to proper only when it surely is a proper noun, else common. A nickname or title of its own (capitalised as a name) for a character or place already named is not a new entry: put it in that entry's aliases. For a character, put its current level in meta (level, stage){profile} Record the relationships: between characters, with factions, a character's current level, the skills a character has, which place lies in which (the map), each with a note in {l} on the circumstances (how it came about, what one calls the other). Write every translated name, summary, free relation and note in {l} only, never mixing languages. In Vietnamese, the translated name of a person, sect or place of a Korean, Chinese or Japanese story is always its Sino-Vietnamese (Hán-Việt) reading, also when the original is an English translation that romanizes it (Seol-Hwi → Tuyết Huy, Ah Ryeong → A Linh, Hye Un → Huệ Vân), never the Latin romanization; summaries and notes call entries by those names; a relation is one of the codes or a few {l} words, never English words. Record all the chapter shows about an entry, later events included (spoilers are fine), and link it to the others it involves; do not guess.{names}"
    )
}

pub fn learn_prompt(lang: &str, genre: &str) -> String {
    if lang == "vi" {
        return format!(
            "{} Dùng các công cụ: wiki_search để xem wiki đã biết gì (tìm cả biệt danh trước khi thêm mục mới), wiki_upsert để thêm hoặc cập nhật một mục, wiki_relate để ghi quan hệ (thêm cả hai mục trước). Khi wiki đã cập nhật xong, trả lời DONE.",
            learn_rules(lang, genre, true)
        );
    }
    format!(
        "{} Use the tools: wiki_search to check what is known (search a nickname too before adding it as new), wiki_upsert to add or update an entry, wiki_relate for relationships (add both entries first). When the wiki is up to date, reply with DONE.",
        learn_rules(lang, genre, true)
    )
}

/// The JSON object the AI answers with when it does not use the tools.
pub fn json_shape(lang: &str, full: bool) -> String {
    let meta = meta_doc(lang == "vi", full);
    if lang == "vi" {
        return format!(
            "{{\"entries\": [{{\"name\": tên gốc, \"noun\": \"proper\" (danh từ riêng) hoặc \"common\" (danh từ chung, sẽ bị bỏ), \"kind\": một trong {KINDS_VI}, \"translated\": tên riêng trong bản tiếng Việt, \"aliases\": [tên riêng khác, biệt hiệu của mục này; không ghi đại từ hay cách gọi chung], \"summary\": tối đa ba câu tiếng Việt, \"rank\": số bậc, chỉ cho level, \"meta\": {meta}}}], \"relations\": [{{\"from\": tên gốc, \"to\": tên gốc, \"relation\": một trong {RELS_VI} (nếu không có loại nào hợp thì vài chữ tiếng Việt), \"note\": hoàn cảnh, bằng tiếng Việt}}]}}"
        );
    }
    format!(
        "{{\"entries\": [{{\"name\": original name, \"noun\": \"proper\" (a proper noun) or \"common\" (a common noun, dropped), \"kind\": one of {}, \"translated\": the name in the translation, \"aliases\": [other proper names and nicknames of it; never a pronoun or generic way of calling it], \"summary\": at most three sentences in {l}, \"rank\": number for a level only, \"meta\": {meta}}}], \"relations\": [{{\"from\": original name, \"to\": original name, \"relation\": one of {} (else a few words in {l}), \"note\": the circumstances in {l}}}]}}",
        KINDS.join(", "),
        REL_TYPES.join(", "),
        l = lang_name(lang),
    )
}

pub fn json_prompt(lang: &str, genre: &str) -> String {
    if lang == "vi" {
        return format!(
            "{} Chỉ trả về đúng một đối tượng JSON, không gì khác (giữ nguyên tên khóa và mã tiếng Anh): {}",
            learn_rules(lang, genre, true),
            json_shape(lang, true)
        );
    }
    format!(
        "{} Reply with only one JSON object and nothing else: {}",
        learn_rules(lang, genre, true),
        json_shape(lang, true)
    )
}

/// What a translation prompt adds so the same request also feeds the wiki: after the
/// translated text, `mark` on its own line and the facts of that part as JSON.
pub fn extract_prompt(lang: &str, mark: &str, genre: &str) -> String {
    let cast = crate::modules::cast::prompts::shape(lang);
    if lang == "vi" {
        return format!(
            "\n\nGHI WIKI. {} Sau phần văn bản đã viết, viết một dòng chỉ có {mark}, rồi đúng một đối tượng JSON, không gì khác (giữ nguyên tên khóa và mã tiếng Anh): {}, thêm hai danh sách: {cast}. Nếu văn bản không có gì đáng ghi, viết {{\"entries\": [], \"relations\": []}}.",
            learn_rules(lang, genre, false),
            json_shape(lang, false),
        );
    }
    format!(
        "\n\nAlso keep the novel's wiki. {} After the translated text, write a line with only {mark}, then one JSON object and nothing else: {}, with two more lists in it: {cast}. When the text shows nothing worth keeping, write {{\"entries\": [], \"relations\": []}}.",
        learn_rules(lang, genre, false),
        json_shape(lang, false),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tools_ask_whether_a_name_is_proper() {
        for lang in ["vi", "en"] {
            let part = part_tools(lang).to_string();
            let learn = learn_tools(lang).to_string();
            for t in [&part, &learn] {
                assert!(t.contains("\"noun\""), "{lang}");
                assert!(t.contains("\"common\""), "{lang}");
            }
            assert!(json_shape(lang, true).contains("noun"), "{lang}");
        }
    }

    #[test]
    fn a_translation_part_asks_only_for_names_and_relations() {
        // The profile, grades and leaders are asked when a chapter is learnt on its
        // own, not in the request that also translates.
        for lang in ["vi", "en"] {
            let part = format!(
                "{}{}{}",
                tool_prompt(lang, "xianxia"),
                learn_rules(lang, "xianxia", false),
                part_tools(lang)
            );
            for word in [
                "personality",
                "difficulty",
                "ghi quan hệ equivalent_to",
                "record equivalent_to",
                "leader_of từ",
                "record leader_of",
            ] {
                assert!(!part.contains(word), "{lang}: {word}");
            }
            assert!(part.contains("stage_name"), "{lang}");
            let learn = format!(
                "{}{}{}",
                learn_prompt(lang, "xianxia"),
                json_prompt(lang, "xianxia"),
                learn_tools(lang)
            );
            for word in ["personality", "difficulty", "equivalent_to"] {
                assert!(learn.contains(word), "{lang}: {word}");
            }
        }
    }

    #[test]
    fn a_nonfiction_book_keeps_its_original_names() {
        assert!(learn_rules("vi", "nonfiction", true).contains("tên gốc tiếng Anh"));
        assert!(learn_rules("en", "nonfiction", true).contains("non-fiction"));
        assert!(!learn_rules("vi", "xianxia", true).contains("tài liệu thực tế"));
    }

    #[test]
    fn the_learn_prompts_have_no_template_braces() {
        for lang in ["vi", "en"] {
            for p in [learn_prompt(lang, ""), json_prompt(lang, "")] {
                assert!(!p.contains("{{") && !p.contains("}}"), "{p}");
            }
        }
    }

    #[test]
    fn the_extract_prompt_asks_for_names_and_relations_after_the_mark() {
        for lang in ["vi", "en"] {
            let part = extract_prompt(lang, "@@", "xianxia");
            for word in ["personality", "difficulty", "record leader_of"] {
                assert!(!part.contains(word), "{lang}: {word}");
            }
            assert!(part.contains("stage_name"), "{lang}");
            assert!(part.contains("@@"), "{lang}");
        }
        assert!(extract_prompt("vi", "@@", "nonfiction").contains("tên gốc tiếng Anh"));
    }
}
