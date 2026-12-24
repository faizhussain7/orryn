use super::tongue::Script::{self, *};

pub struct Language {
    pub code: &'static str,
    pub name: &'static str,
}

pub struct Clues {
    pub code: &'static str,
    pub scripts: &'static [Script],
    pub words: &'static str,
    pub marks: &'static str,
    pub calls: &'static [&'static str],
}

const fn language(code: &'static str, name: &'static str) -> Language {
    Language { code, name }
}

const fn clues(
    code: &'static str,
    scripts: &'static [Script],
    marks: &'static str,
    words: &'static str,
    calls: &'static [&'static str],
) -> Clues {
    Clues { code, scripts, words, marks, calls }
}

pub const LANGUAGES: &[Language] = &[
    language("en", "English"),
    language("es", "Spanish"),
    language("fr", "French"),
    language("de", "German"),
    language("it", "Italian"),
    language("pt", "Portuguese"),
    language("nl", "Dutch"),
    language("pl", "Polish"),
    language("tr", "Turkish"),
    language("id", "Indonesian"),
    language("vi", "Vietnamese"),
    language("ro", "Romanian"),
    language("sv", "Swedish"),
    language("fi", "Finnish"),
    language("cs", "Czech"),
    language("hu", "Hungarian"),
    language("hi", "Hindi"),
    language("mr", "Marathi"),
    language("ur", "Urdu"),
    language("ar", "Arabic"),
    language("fa", "Persian"),
    language("ru", "Russian"),
    language("uk", "Ukrainian"),
    language("zh", "Chinese"),
    language("ja", "Japanese"),
    language("ko", "Korean"),
    language("bn", "Bengali"),
    language("te", "Telugu"),
    language("ta", "Tamil"),
    language("gu", "Gujarati"),
    language("pa", "Punjabi"),
    language("kn", "Kannada"),
    language("ml", "Malayalam"),
    language("th", "Thai"),
    language("el", "Greek"),
    language("he", "Hebrew"),
];

pub const CLUES: &[Clues] = &[
    clues("id", &[Latin], "",
        "ada adalah aku anda apa apakah atau bagaimana baik banyak bantu berapa besok bisa buka buat cerita ceritakan cuaca dan dari dengan di dia hari harus halo ingatkan ini itu jam jelaskan juga kabar kalau kamu kapan karena ke kenapa kita lagi lelucon lucu mau mana mengapa musik nama orang pada putar satu saya sebuah sekarang selamat siapa sudah tentang terima tidak tolong untuk waktu yang",
        &["halo", "selamat pagi", "selamat malam", "apa kabar", "terima kasih", "ya", "ya tolong", "tidak", "sampai jumpa", "apa yang bisa kamu lakukan", "ceritakan lelucon", "ceritakan sebuah lelucon", "siapa kamu", "siapa namamu", "bantu saya", "bagaimana cuaca hari ini"]),
    clues("hi", &[Devanagari], "",
        "अब अभी आज आप आपका इस उस एक ऐसा और कब कर करना करो कल कहाँ का कि की कितना कितने कुछ के कैसा कैसे को कौन क्या क्यों खोलो गया चाहिए चुटकुला जी जो तक तुम तो था थी दिन दिलाना दो धन्यवाद नमस्ते नहीं ने पर बजे बताओ बताइए बहुत बात भी मुझे में मेरा मेरी मेरे मैं मौसम यह ये याद रहा रहे लिए वह वाला समय सकता सकते सुनाओ से हम है हैं हुआ हुए हूँ हूं हो",
        &["नमस्ते", "हेलो", "हैलो", "आप कैसे हैं", "तुम कैसे हो", "क्या हाल है", "धन्यवाद", "शुक्रिया", "हाँ", "नहीं", "ठीक है", "अलविदा", "तुम क्या कर सकते हो", "आप क्या कर सकते हैं", "मुझे एक चुटकुला सुनाओ", "तुम्हारा नाम क्या है", "तुम कौन हो", "मेरी मदद करो", "समय क्या हुआ है", "आज मौसम कैसा है", "यूट्यूब खोलो"]),
    clues("mr", &[Devanagari], "ळ",
        "आज आणि आता आपण आहे आहेत आहात उद्या एक कधी कर करा करू कशी कसा कसे काय किती कुठे कोण कोणता झाले तर ते तो तुझे तू तुम्ही दाखवा धन्यवाद नको नमस्कार नाही पण फक्त मग मध्ये मला मदत मी माझा माझी माझे या येथे वाजले विनोद सांग सांगा हवामान ही हे हो होते",
        &["नमस्कार", "तू कसा आहेस", "तुम्ही कसे आहात", "धन्यवाद", "हो", "नाही", "ठीक आहे", "तू काय करू शकतोस", "मला एक विनोद सांग", "तुझे नाव काय आहे", "तू कोण आहेस", "मला मदत कर", "आज हवामान कसे आहे"]),
    clues("ur", &[Arabic], "ٹڈڑںےھہ",
        "آج آپ اب ابھی اس اور ایک اے بتائیں بتاؤ بجے بھی بہت پر پھر تم تھا تو ٹھیک جو چاہیے حال دن دو سے سب سلام سناؤ شکریہ کا کب کتنا کتنے کر کرو کریں کل کو کون کوئی کہ کہاں کھولو کی کیا کیسا کیسے کیوں کے گا لطیفہ لیے مجھے مدد موسم میرا میرے میری میں نہیں نے وقت وہ ہاں ہم ہو ہوا ہوں ہے ہیں یاد یہ",
        &["السلام علیکم", "ہیلو", "آپ کیسے ہیں", "تم کیسے ہو", "کیا حال ہے", "شکریہ", "ہاں", "نہیں", "ٹھیک ہے", "خدا حافظ", "تم کیا کر سکتے ہو", "مجھے ایک لطیفہ سناؤ", "تمہارا نام کیا ہے", "تم کون ہو", "میری مدد کرو", "آج موسم کیسا ہے", "یوٹیوب کھولو"]),
    clues("ar", &[Arabic], "ةىأإؤئ",
        "أخبرني أريد أن أنا أنت أو أي إلى اذا الآن التي الجو الذي الساعة السلام الطقس الله اليوم ان او اخبرني افتح بعد حال حالك دقائق ذكرني ذلك شغل شكرا صباح على عليكم عن غدا في قل كل كم كيف كان لا لماذا لكن لو لي ليس ما ماذا متى مرحبا مساء مع من ممكن موسيقى نعم نكتة هذا هذه هل هو هي و وش يا يمكنك شو ايش",
        &["مرحبا", "السلام عليكم", "أهلا", "صباح الخير", "مساء الخير", "كيف حالك", "كيف حالك اليوم", "شكرا", "شكرا لك", "نعم", "نعم من فضلك", "لا", "مع السلامة", "ماذا يمكنك أن تفعل", "أخبرني نكتة", "ما اسمك", "من أنت", "ساعدني", "كم الساعة الآن", "كم الساعة", "كيف الطقس اليوم"]),
    clues("fa", &[Arabic], "ژ",
        "آب آن آیا است از الان امروز او این با باز باید بده برای بگو به بود تا تو جوک چرا چطور چطوری چقدر چند چه چی چیست خوب خوبی را ساعت سلام شما شنبه فردا فقط کجا کمک کن کنم کنی که کی لطفا ما ممنون من می میشه نه نیست هست هم هوا هوای و یک یه",
        &["سلام", "صبح بخیر", "شب بخیر", "حالت چطوره", "حال شما چطور است", "ممنون", "متشکرم", "بله", "نه", "خداحافظ", "چه کاری می توانی انجام دهی", "یک جوک بگو", "اسمت چیه", "تو کی هستی", "کمکم کن", "ساعت چند است", "هوا امروز چطور است"]),
    clues("bn", &[Bengali], "", "",
        &["নমস্কার", "হ্যালো", "আসসালামু আলাইকুম", "কেমন আছো", "আপনি কেমন আছেন", "ধন্যবাদ", "হ্যাঁ", "না", "তুমি কী করতে পারো", "আমাকে একটা কৌতুক বলো", "তোমার নাম কী", "তুমি কে", "আমাকে সাহায্য করো", "এখন কটা বাজে", "আজ আবহাওয়া কেমন"]),
    clues("te", &[Telugu], "", "",
        &["నమస్కారం", "నమస్తే", "హలో", "ఎలా ఉన్నారు", "ఎలా ఉన్నావు", "ధన్యవాదాలు", "అవును", "కాదు", "నువ్వు ఏమి చేయగలవు", "నాకు ఒక జోక్ చెప్పు", "నీ పేరు ఏమిటి", "నువ్వు ఎవరు", "నాకు సహాయం చెయ్యి", "ఇప్పుడు సమయం ఎంత", "ఈ రోజు వాతావరణం ఎలా ఉంది"]),
    clues("ta", &[Tamil], "", "",
        &["வணக்கம்", "ஹலோ", "எப்படி இருக்கிறீர்கள்", "எப்படி இருக்கிறாய்", "நன்றி", "ஆமாம்", "இல்லை", "நீ என்ன செய்ய முடியும்", "ஒரு நகைச்சுவை சொல்", "உன் பெயர் என்ன", "நீ யார்", "எனக்கு உதவு", "இப்போது மணி என்ன", "இன்று வானிலை எப்படி"]),
    clues("gu", &[Gujarati], "", "", &["નમસ્તે", "કેમ છો", "આભાર", "હા", "ના", "કેટલા વાગ્યા", "આજે હવામાન કેવું છે"]),
    clues("pa", &[Gurmukhi], "", "", &["ਸਤ ਸ੍ਰੀ ਅਕਾਲ", "ਕੀ ਹਾਲ ਹੈ", "ਧੰਨਵਾਦ", "ਹਾਂ", "ਨਹੀਂ", "ਕਿੰਨੇ ਵਜੇ ਹਨ"]),
    clues("kn", &[Kannada], "", "", &["ನಮಸ್ಕಾರ", "ಹೇಗಿದ್ದೀರಾ", "ಧನ್ಯವಾದಗಳು", "ಹೌದು", "ಇಲ್ಲ", "ಈಗ ಸಮಯ ಎಷ್ಟು"]),
    clues("ml", &[Malayalam], "", "", &["നമസ്കാരം", "സുഖമാണോ", "നന്ദി", "അതെ", "ഇല്ല", "ഇപ്പോൾ സമയം എത്രയായി"]),
];

pub fn name(code: &str) -> Option<&'static str> {
    LANGUAGES.iter().find(|one| one.code == code).map(|one| one.name)
}
