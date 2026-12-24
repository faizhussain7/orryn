use chrono::{DateTime, Datelike, Duration, Local, Locale};

use super::orders::{self, Order};
use super::tongue::Script;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Quick {
    Time(&'static str),
    Date(&'static str),
    Battery(&'static str),
    Online(&'static str),
    Stop,
    Day,
    Open(&'static str, String),
    Order(&'static str, Order),
}

struct Phrases {
    code: &'static str,
    place: Locale,
    time: &'static [&'static str],
    date: &'static [&'static str],
    battery: &'static [&'static str],
    online: &'static [&'static str],
    stop: &'static [&'static str],
    day: &'static [&'static str],
    open: &'static [(&'static str, &'static str)],
    say_time: &'static str,
    say_date: &'static str,
    dates: &'static str,
    say_battery: &'static str,
    yes: &'static str,
    no: &'static str,
    opening: &'static str,
    shown: &'static str,
    tap: &'static str,
    hello: &'static str,
}

const ALL: [Phrases; 20] = [
    Phrases {
        code: "en",
        place: Locale::en_US,
        time: &["what time is it", "whats the time", "what is the time", "tell me the time", "what time is it now"],
        date: &["what day is it", "whats the date", "what is the date", "what is todays date", "whats todays date", "what day is it today"],
        battery: &["battery level", "how much battery", "how much battery is left", "how much battery do i have", "whats my battery", "what is the battery level", "check the battery"],
        online: &["am i online", "am i connected", "is the internet working", "do i have internet"],
        stop: &["stop", "stop talking", "be quiet", "never mind", "cancel", "thats enough"],
        day: &["brief me", "whats my day", "whats my day look like", "what does my day look like", "good morning", "give me my briefing", "daily briefing"],
        open: &[("open ", ""), ("launch ", ""), ("start ", "")],
        say_time: "It's {}.",
        say_date: "It's {}.",
        dates: "%A, %B %-d",
        say_battery: "The battery is at {} percent.",
        yes: "You're online.",
        no: "You're offline.",
        opening: "Opening {}.",
        shown: "It's on your screen.",
        tap: "I need your OK on the screen.",
        hello: "Hi, I'm Orryn. This is how I sound.",
    },
    Phrases {
        code: "es",
        place: Locale::es_ES,
        time: &["que hora es", "dime la hora", "que hora es ahora", "que horas son"],
        date: &["que dia es", "que dia es hoy", "que fecha es hoy", "cual es la fecha"],
        battery: &["cuanta bateria tengo", "cuanta bateria queda", "cuanta bateria me queda", "nivel de bateria"],
        online: &["estoy conectado", "tengo internet", "hay internet", "funciona internet"],
        stop: &["para", "basta", "callate", "silencio", "cancela", "detente"],
        day: &["buenos dias", "como es mi dia", "que tengo hoy", "resumen del dia"],
        open: &[("abre ", ""), ("abrir ", "")],
        say_time: "Son las {}.",
        say_date: "Hoy es {}.",
        dates: "%A, %-d de %B",
        say_battery: "La batería está al {} por ciento.",
        yes: "Tienes conexión.",
        no: "No tienes conexión.",
        opening: "Abriendo {}.",
        shown: "Está en la pantalla.",
        tap: "Necesito tu permiso en la pantalla.",
        hello: "Hola, soy Orryn. Así sueno yo.",
    },
    Phrases {
        code: "fr",
        place: Locale::fr_FR,
        time: &["quelle heure est il", "il est quelle heure", "quelle heure il est", "donne moi l heure"],
        date: &["quel jour sommes nous", "on est quel jour", "quelle est la date", "quelle est la date d aujourd hui"],
        battery: &["combien de batterie", "niveau de batterie", "combien il reste de batterie", "quel est le niveau de la batterie"],
        online: &["suis je connecte", "est ce que j ai internet", "internet marche"],
        stop: &["arrete", "stop", "tais toi", "silence", "annule", "ca suffit"],
        day: &["bonjour", "quel est mon programme", "resume ma journee", "qu est ce que j ai aujourd hui"],
        open: &[("ouvre ", ""), ("ouvrir ", ""), ("lance ", "")],
        say_time: "Il est {}.",
        say_date: "Nous sommes {}.",
        dates: "%A %-d %B",
        say_battery: "La batterie est à {} pour cent.",
        yes: "Tu es en ligne.",
        no: "Tu es hors ligne.",
        opening: "J'ouvre {}.",
        shown: "C'est à l'écran.",
        tap: "J'ai besoin de ton accord à l'écran.",
        hello: "Bonjour, je suis Orryn. Voici ma voix.",
    },
    Phrases {
        code: "de",
        place: Locale::de_DE,
        time: &["wie spat ist es", "wie viel uhr ist es", "wieviel uhr ist es", "sag mir die uhrzeit"],
        date: &["welcher tag ist heute", "welches datum ist heute", "was ist heute fur ein tag", "der wievielte ist heute"],
        battery: &["wie voll ist der akku", "akkustand", "wie viel akku habe ich", "wie viel akku habe ich noch"],
        online: &["bin ich online", "habe ich internet", "geht das internet"],
        stop: &["stopp", "stop", "halt", "sei still", "ruhe", "abbrechen", "genug"],
        day: &["guten morgen", "was steht heute an", "wie sieht mein tag aus", "tagesuberblick"],
        open: &[("offne ", ""), ("starte ", "")],
        say_time: "Es ist {} Uhr.",
        say_date: "Heute ist {}.",
        dates: "%A, der %-d. %B",
        say_battery: "Der Akku ist bei {} Prozent.",
        yes: "Du bist online.",
        no: "Du bist offline.",
        opening: "Ich öffne {}.",
        shown: "Es steht auf dem Bildschirm.",
        tap: "Ich brauche dein OK auf dem Bildschirm.",
        hello: "Hallo, ich bin Orryn. So klinge ich.",
    },
    Phrases {
        code: "it",
        place: Locale::it_IT,
        time: &["che ore sono", "che ora e", "dimmi l ora", "che ora sono"],
        date: &["che giorno e", "che giorno e oggi", "che data e oggi", "qual e la data"],
        battery: &["quanta batteria ho", "quanta batteria resta", "livello della batteria", "quanta batteria mi rimane"],
        online: &["sono online", "sono connesso", "c e internet", "ho internet"],
        stop: &["fermati", "basta", "stop", "zitto", "silenzio", "annulla"],
        day: &["buongiorno", "com e la mia giornata", "cosa ho oggi", "riassunto della giornata"],
        open: &[("apri ", ""), ("avvia ", "")],
        say_time: "Sono le {}.",
        say_date: "Oggi è {}.",
        dates: "%A %-d %B",
        say_battery: "La batteria è al {} per cento.",
        yes: "Sei online.",
        no: "Sei offline.",
        opening: "Apro {}.",
        shown: "È sullo schermo.",
        tap: "Mi serve il tuo OK sullo schermo.",
        hello: "Ciao, sono Orryn. Questa è la mia voce.",
    },
    Phrases {
        code: "pt",
        place: Locale::pt_BR,
        time: &["que horas sao", "que hora e", "me diga as horas", "que horas sao agora"],
        date: &["que dia e hoje", "que dia e", "qual e a data", "qual e a data de hoje"],
        battery: &["quanta bateria tenho", "nivel da bateria", "quanto tem de bateria", "quanta bateria falta"],
        online: &["estou online", "estou conectado", "tem internet", "tenho internet"],
        stop: &["pare", "para", "chega", "silencio", "cancela", "quieto"],
        day: &["bom dia", "como esta meu dia", "o que tenho hoje", "resumo do dia"],
        open: &[("abra ", ""), ("abre ", ""), ("abrir ", "")],
        say_time: "São {}.",
        say_date: "Hoje é {}.",
        dates: "%A, %-d de %B",
        say_battery: "A bateria está em {} por cento.",
        yes: "Você está online.",
        no: "Você está offline.",
        opening: "Abrindo {}.",
        shown: "Está na tela.",
        tap: "Preciso do seu OK na tela.",
        hello: "Olá, eu sou o Orryn. Esta é a minha voz.",
    },
    Phrases {
        code: "ru",
        place: Locale::ru_RU,
        time: &["который час", "сколько времени", "сколько сейчас времени", "скажи время"],
        date: &["какой сегодня день", "какое сегодня число", "какая сегодня дата"],
        battery: &["сколько заряда", "какой заряд батареи", "уровень заряда", "сколько осталось заряда"],
        online: &["я онлайн", "есть интернет", "интернет работает"],
        stop: &["стоп", "хватит", "замолчи", "тихо", "отмена", "остановись"],
        day: &["доброе утро", "какие планы на сегодня", "что у меня сегодня", "сводка дня"],
        open: &[("открой ", ""), ("запусти ", "")],
        say_time: "Сейчас {}.",
        say_date: "Сегодня {}.",
        dates: "%A, %-d %B",
        say_battery: "Заряд батареи {} процентов.",
        yes: "Интернет есть.",
        no: "Интернета нет.",
        opening: "Открываю {}.",
        shown: "Это на экране.",
        tap: "Подтвердите на экране.",
        hello: "Привет, я Оррин. Вот как я звучу.",
    },
    Phrases {
        code: "ar",
        place: Locale::ar_EG,
        time: &["كم الساعة", "كم الساعة الان", "الساعة كم", "ما هو الوقت"],
        date: &["ما هو اليوم", "ما هو تاريخ اليوم", "ما تاريخ اليوم", "اليوم كم"],
        battery: &["كم نسبة البطارية", "كم البطارية", "مستوى البطارية", "كم بقي من البطارية"],
        online: &["هل انا متصل", "هل يوجد انترنت", "هل الانترنت يعمل"],
        stop: &["توقف", "اسكت", "كفى", "الغاء", "قف"],
        day: &["صباح الخير", "ما هو جدولي اليوم", "ماذا لدي اليوم", "ملخص اليوم"],
        open: &[("افتح ", ""), ("شغل ", "")],
        say_time: "الساعة {}.",
        say_date: "اليوم {}.",
        dates: "%A %-d %B",
        say_battery: "نسبة البطارية {} بالمئة.",
        yes: "أنت متصل بالإنترنت.",
        no: "أنت غير متصل بالإنترنت.",
        opening: "أفتح {}.",
        shown: "ستجده على الشاشة.",
        tap: "أحتاج موافقتك على الشاشة.",
        hello: "مرحبا، أنا أورين. هذا هو صوتي.",
    },
    Phrases {
        code: "hi",
        place: Locale::hi_IN,
        time: &["कितने बजे हैं", "समय क्या है", "टाइम क्या हुआ है", "अभी कितने बजे हैं", "क्या समय हुआ है"],
        date: &["आज कौन सा दिन है", "आज क्या तारीख है", "आज की तारीख क्या है", "आज कौन सी तारीख है"],
        battery: &["बैटरी कितनी है", "कितनी बैटरी बची है", "बैटरी कितनी बची है"],
        online: &["क्या मैं ऑनलाइन हूं", "इंटरनेट चल रहा है", "क्या इंटरनेट चल रहा है"],
        stop: &["रुको", "रुक जाओ", "बस", "चुप", "बंद करो", "रहने दो"],
        day: &["सुप्रभात", "गुड मॉर्निंग", "आज मेरा दिन कैसा है", "आज क्या क्या है"],
        open: &[("", " खोलो"), ("", " खोलें"), ("", " चालू करो")],
        say_time: "अभी {} बजे हैं।",
        say_date: "आज {} है।",
        dates: "%A, %-d %B",
        say_battery: "बैटरी {} प्रतिशत है।",
        yes: "आप ऑनलाइन हैं।",
        no: "आप ऑफ़लाइन हैं।",
        opening: "{} खोल रहा हूँ।",
        shown: "यह स्क्रीन पर है।",
        tap: "स्क्रीन पर आपकी अनुमति चाहिए।",
        hello: "नमस्ते, मैं ऑरिन हूँ। मेरी आवाज़ ऐसी है।",
    },
    Phrases {
        code: "zh",
        place: Locale::zh_CN,
        time: &["现在几点", "现在几点了", "几点了", "现在是几点"],
        date: &["今天几号", "今天星期几", "今天是几号", "今天是什么日子"],
        battery: &["还有多少电", "电量多少", "电池还有多少电", "剩多少电"],
        online: &["有网吗", "能上网吗", "网络正常吗", "我在线吗"],
        stop: &["停", "停下", "停止", "别说了", "安静", "取消"],
        day: &["早上好", "今天有什么安排", "今天的安排", "今日简报"],
        open: &[("打开", ""), ("启动", "")],
        say_time: "现在是{}。",
        say_date: "今天是{}。",
        dates: "%-m月%-d日，%A",
        say_battery: "电量还有百分之{}。",
        yes: "网络已连接。",
        no: "现在没有网络。",
        opening: "正在打开{}。",
        shown: "已经显示在屏幕上了。",
        tap: "请在屏幕上确认。",
        hello: "你好，我是 Orryn。这是我的声音。",
    },
    Phrases {
        code: "ja",
        place: Locale::ja_JP,
        time: &["今何時", "今何時ですか", "何時ですか", "時間を教えて"],
        date: &["今日は何日", "今日は何日ですか", "今日は何曜日", "今日は何曜日ですか"],
        battery: &["バッテリー残量は", "バッテリーはどれくらい", "電池はどれくらい", "充電はあとどれくらい"],
        online: &["ネットにつながってる", "インターネットにつながっていますか", "オンラインですか"],
        stop: &["止めて", "ストップ", "静かにして", "もういい", "やめて", "キャンセル"],
        day: &["おはよう", "おはようございます", "今日の予定は", "今日の予定を教えて"],
        open: &[("", "を開いて"), ("", "を起動して")],
        say_time: "{}です。",
        say_date: "今日は{}です。",
        dates: "%-m月%-d日、%A",
        say_battery: "バッテリーは{}パーセントです。",
        yes: "オンラインです。",
        no: "オフラインです。",
        opening: "{}を開きます。",
        shown: "画面に表示しました。",
        tap: "画面で許可してください。",
        hello: "こんにちは、オーリンです。これが私の声です。",
    },
    Phrases {
        code: "ko",
        place: Locale::ko_KR,
        time: &["지금 몇 시야", "몇 시야", "지금 몇 시예요", "지금 몇 시"],
        date: &["오늘 며칠이야", "오늘 무슨 요일이야", "오늘 날짜가 뭐야", "오늘 며칠"],
        battery: &["배터리 얼마나 남았어", "배터리 몇 퍼센트야", "배터리 잔량"],
        online: &["인터넷 돼", "인터넷 연결됐어", "온라인이야"],
        stop: &["그만", "멈춰", "조용히 해", "취소", "됐어"],
        day: &["좋은 아침", "오늘 일정 알려줘", "오늘 일정이 뭐야", "오늘 뭐 있어"],
        open: &[("", " 열어줘"), ("", " 열어"), ("", " 실행해줘")],
        say_time: "지금은 {}입니다.",
        say_date: "오늘은 {}입니다.",
        dates: "%-m월 %-d일 %A",
        say_battery: "배터리는 {}퍼센트입니다.",
        yes: "인터넷에 연결되어 있습니다.",
        no: "인터넷에 연결되어 있지 않습니다.",
        opening: "{} 열게요.",
        shown: "화면에 표시했습니다.",
        tap: "화면에서 허락해 주세요.",
        hello: "안녕하세요, 오린이에요. 제 목소리는 이렇습니다.",
    },
    Phrases {
        code: "tr",
        place: Locale::tr_TR,
        time: &["saat kac", "su an saat kac", "saati soyle"],
        date: &["bugun gunlerden ne", "bugun ayin kaci", "bugunun tarihi ne", "bugun hangi gun"],
        battery: &["pil ne kadar", "ne kadar sarj kaldi", "sarj ne kadar", "pil seviyesi"],
        online: &["internet var mi", "cevrimici miyim", "internet calisiyor mu"],
        stop: &["dur", "yeter", "sus", "iptal", "sessiz ol"],
        day: &["gunaydin", "bugun ne var", "bugunku programim ne", "gun ozeti"],
        open: &[("", " ac"), ("", " uygulamasini ac")],
        say_time: "Saat {}.",
        say_date: "Bugün {}.",
        dates: "%-d %B %A",
        say_battery: "Pil yüzde {}.",
        yes: "Çevrimiçisin.",
        no: "Çevrimdışısın.",
        opening: "{} açılıyor.",
        shown: "Ekranda görebilirsin.",
        tap: "Ekrandan onayın gerekiyor.",
        hello: "Merhaba, ben Orryn. Sesim böyle.",
    },
    Phrases {
        code: "id",
        place: Locale::id_ID,
        time: &["jam berapa sekarang", "jam berapa", "sekarang jam berapa", "pukul berapa sekarang"],
        date: &["hari ini hari apa", "tanggal berapa hari ini", "hari ini tanggal berapa"],
        battery: &["berapa baterainya", "sisa baterai berapa", "berapa persen baterai", "baterai tinggal berapa"],
        online: &["apakah saya online", "ada internet", "internet jalan"],
        stop: &["berhenti", "stop", "diam", "cukup", "batal"],
        day: &["selamat pagi", "apa jadwal saya hari ini", "ada apa hari ini", "ringkasan hari ini"],
        open: &[("buka ", ""), ("jalankan ", "")],
        say_time: "Sekarang jam {}.",
        say_date: "Hari ini {}.",
        dates: "%A, %-d %B",
        say_battery: "Baterai tinggal {} persen.",
        yes: "Kamu sedang online.",
        no: "Kamu sedang offline.",
        opening: "Membuka {}.",
        shown: "Sudah ada di layar.",
        tap: "Saya butuh izinmu di layar.",
        hello: "Halo, saya Orryn. Beginilah suara saya.",
    },
    Phrases {
        code: "vi",
        place: Locale::vi_VN,
        time: &["may gio roi", "bay gio la may gio", "may gio"],
        date: &["hom nay la thu may", "hom nay ngay may", "hom nay la ngay bao nhieu"],
        battery: &["con bao nhieu pin", "pin con bao nhieu", "muc pin"],
        online: &["co mang khong", "co internet khong", "toi co dang online khong"],
        stop: &["dung lai", "dung", "im lang", "thoi", "huy"],
        day: &["chao buoi sang", "hom nay co gi", "lich hom nay", "tom tat hom nay"],
        open: &[("mo ", ""), ("khoi dong ", "")],
        say_time: "Bây giờ là {}.",
        say_date: "Hôm nay là {}.",
        dates: "%A, ngày %-d %B",
        say_battery: "Pin còn {} phần trăm.",
        yes: "Bạn đang có mạng.",
        no: "Bạn đang không có mạng.",
        opening: "Đang mở {}.",
        shown: "Nó ở trên màn hình.",
        tap: "Tôi cần bạn đồng ý trên màn hình.",
        hello: "Xin chào, tôi là Orryn. Đây là giọng của tôi.",
    },
    Phrases {
        code: "bn",
        place: Locale::bn_IN,
        time: &["কটা বাজে", "এখন কটা বাজে", "এখন কয়টা বাজে", "সময় কত"],
        date: &["আজ কত তারিখ", "আজ কি বার", "আজকের তারিখ কত"],
        battery: &["ব্যাটারি কত আছে", "কত ব্যাটারি আছে", "ব্যাটারি কত"],
        online: &["আমি কি অনলাইন", "ইন্টারনেট আছে কি", "ইন্টারনেট চলছে"],
        stop: &["থামো", "থাম", "চুপ", "বন্ধ করো", "বাতিল"],
        day: &["সুপ্রভাত", "আজ আমার কি আছে", "আজকের কাজ কি", "শুভ সকাল"],
        open: &[("", " খোলো"), ("", " খুলুন")],
        say_time: "এখন {} বাজে।",
        say_date: "আজ {}।",
        dates: "%A, %-d %B",
        say_battery: "ব্যাটারি {} শতাংশ আছে।",
        yes: "আপনি অনলাইনে আছেন।",
        no: "আপনি অফলাইনে আছেন।",
        opening: "{} খুলছি।",
        shown: "এটা স্ক্রিনে আছে।",
        tap: "স্ক্রিনে আপনার অনুমতি দরকার।",
        hello: "নমস্কার, আমি অরিন। আমার কণ্ঠ এমন।",
    },
    Phrases {
        code: "ur",
        place: Locale::ur_PK,
        time: &["کیا وقت ہوا ہے", "کتنے بجے ہیں", "ابھی کتنے بجے ہیں", "وقت کیا ہے"],
        date: &["آج کون سا دن ہے", "آج کیا تاریخ ہے", "آج کی تاریخ کیا ہے"],
        battery: &["بیٹری کتنی ہے", "کتنی بیٹری باقی ہے"],
        online: &["کیا میں آن لائن ہوں", "انٹرنیٹ چل رہا ہے"],
        stop: &["رکو", "رک جاؤ", "بس", "چپ", "بند کرو"],
        day: &["صبح بخیر", "آج میرا دن کیسا ہے", "آج کیا کیا ہے"],
        open: &[("", " کھولو"), ("", " کھولیں")],
        say_time: "ابھی {} بجے ہیں۔",
        say_date: "آج {} ہے۔",
        dates: "%A، %-d %B",
        say_battery: "بیٹری {} فیصد ہے۔",
        yes: "آپ آن لائن ہیں۔",
        no: "آپ آف لائن ہیں۔",
        opening: "{} کھول رہا ہوں۔",
        shown: "یہ اسکرین پر ہے۔",
        tap: "اسکرین پر آپ کی اجازت چاہیے۔",
        hello: "السلام علیکم، میں اورین ہوں۔ میری آواز ایسی ہے۔",
    },
    Phrases {
        code: "te",
        place: Locale::te_IN,
        time: &["టైం ఎంత", "టైం ఎంత అయింది", "సమయం ఎంత", "ఇప్పుడు టైం ఎంత"],
        date: &["ఈరోజు ఏ రోజు", "ఈరోజు తేదీ ఎంత", "ఇవాళ తేదీ ఎంత"],
        battery: &["బ్యాటరీ ఎంత ఉంది", "ఎంత బ్యాటరీ ఉంది"],
        online: &["ఇంటర్నెట్ ఉందా", "నేను ఆన్లైన్లో ఉన్నానా"],
        stop: &["ఆపు", "ఆగు", "చాలు", "వద్దు"],
        day: &["శుభోదయం", "ఈరోజు నా పనులు ఏమిటి", "ఈరోజు ఏముంది"],
        open: &[("", " ఓపెన్ చెయ్యి"), ("", " తెరువు")],
        say_time: "ఇప్పుడు సమయం {}.",
        say_date: "ఈరోజు {}.",
        dates: "%A, %-d %B",
        say_battery: "బ్యాటరీ {} శాతం ఉంది.",
        yes: "మీరు ఆన్‌లైన్‌లో ఉన్నారు.",
        no: "మీరు ఆఫ్‌లైన్‌లో ఉన్నారు.",
        opening: "{} తెరుస్తున్నాను.",
        shown: "అది స్క్రీన్ మీద ఉంది.",
        tap: "స్క్రీన్ మీద మీ అనుమతి కావాలి.",
        hello: "నమస్కారం, నేను ఓరిన్. నా గొంతు ఇలా ఉంటుంది.",
    },
    Phrases {
        code: "ta",
        place: Locale::ta_IN,
        time: &["மணி என்ன", "இப்போது மணி என்ன", "நேரம் என்ன"],
        date: &["இன்று என்ன நாள்", "இன்று என்ன தேதி", "இன்றைய தேதி என்ன"],
        battery: &["பேட்டரி எவ்வளவு இருக்கு", "பேட்டரி எவ்வளவு இருக்கிறது"],
        online: &["இணையம் இருக்கிறதா", "இன்டர்நெட் இருக்கா"],
        stop: &["நிறுத்து", "போதும்", "அமைதி", "வேண்டாம்"],
        day: &["காலை வணக்கம்", "இன்று என்ன வேலை", "இன்று என்ன இருக்கிறது"],
        open: &[("", " திற"), ("", " ஓபன் பண்ணு")],
        say_time: "இப்போது நேரம் {}.",
        say_date: "இன்று {}.",
        dates: "%A, %-d %B",
        say_battery: "பேட்டரி {} சதவீதம் உள்ளது.",
        yes: "இணைய இணைப்பு உள்ளது.",
        no: "இணைய இணைப்பு இல்லை.",
        opening: "{} திறக்கிறேன்.",
        shown: "அது திரையில் உள்ளது.",
        tap: "திரையில் உங்கள் அனுமதி தேவை.",
        hello: "வணக்கம், நான் ஓரின். என் குரல் இப்படி இருக்கும்.",
    },
    Phrases {
        code: "mr",
        place: Locale::mr_IN,
        time: &["किती वाजले", "किती वाजले आहेत", "आता किती वाजले"],
        date: &["आज कोणता वार आहे", "आज काय तारीख आहे", "आज कोणती तारीख आहे"],
        battery: &["बॅटरी किती आहे", "किती बॅटरी आहे"],
        online: &["इंटरनेट चालू आहे का", "मी ऑनलाइन आहे का"],
        stop: &["थांब", "थांबा", "पुरे", "गप्प", "रद्द कर"],
        day: &["शुभ सकाळ", "आज माझे काय काम आहे", "आज काय आहे"],
        open: &[("", " उघड"), ("", " उघडा")],
        say_time: "आता {} वाजले आहेत.",
        say_date: "आज {} आहे.",
        dates: "%A, %-d %B",
        say_battery: "बॅटरी {} टक्के आहे.",
        yes: "तुम्ही ऑनलाइन आहात.",
        no: "तुम्ही ऑफलाइन आहात.",
        opening: "{} उघडत आहे.",
        shown: "ते स्क्रीनवर आहे.",
        tap: "स्क्रीनवर तुमची परवानगी हवी आहे.",
        hello: "नमस्कार, मी ऑरिन. माझा आवाज असा आहे.",
    },
];

fn phrases(code: &str) -> &'static Phrases {
    ALL.iter().find(|p| p.code == code).unwrap_or(&ALL[0])
}

pub fn commands(code: &str, scripts: &[Script]) -> impl Iterator<Item = &'static str> {
    let own = ALL.iter().find(|p| p.code == code);
    let lists = own.map(|p| [p.time, p.date, p.battery, p.online, p.stop, p.day]).unwrap_or_default();
    let scripts = scripts.to_vec();
    lists.into_iter().flatten().copied().filter(move |phrase| {
        phrase.chars().any(|c| scripts.contains(&Script::of(c)))
    })
}

pub fn simple(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'à'..='å' | 'ā' | 'ă' | 'ą' | 'ạ' | 'ả' | 'ấ'..='ặ' => 'a',
            'ç' | 'ć' | 'č' => 'c',
            'đ' => 'd',
            'è'..='ë' | 'ē' | 'ę' | 'ě' | 'ẹ'..='ệ' => 'e',
            'ì'..='ï' | 'ī' | 'ı' | 'ĩ' | 'ỉ' | 'ị' => 'i',
            'ñ' | 'ń' => 'n',
            'ò'..='ö' | 'ō' | 'ơ' | 'ọ'..='ợ' => 'o',
            'ù'..='ü' | 'ū' | 'ũ' | 'ư' | 'ụ'..='ự' => 'u',
            'ğ' => 'g',
            'ş' | 'š' => 's',
            'ý' | 'ỳ'..='ỹ' => 'y',
            'أ' | 'إ' | 'آ' => 'ا',
            '\u{0300}'..='\u{036f}' | '\u{064b}'..='\u{0652}' | '\u{200b}'..='\u{200f}' | '\'' | '’' => continue,
            _ if c.is_alphanumeric() || joins(c) => c,
            _ => ' ',
        };
        if c != ' ' || !out.ends_with(' ') {
            out.push(c);
        }
    }
    out.trim().to_string()
}

fn joins(c: char) -> bool {
    matches!(c as u32, 0x0900..=0x0dff) && !matches!(c, '।' | '॥')
}

fn changes(mut row: Vec<usize>, a: &[char], b: &[char]) -> Vec<usize> {
    for x in a {
        let mut before = row[0];
        row[0] += 1;
        for (j, y) in b.iter().enumerate() {
            let next = (before + usize::from(x != y)).min(row[j] + 1).min(row[j + 1] + 1);
            before = std::mem::replace(&mut row[j + 1], next);
        }
    }
    row
}

fn distance(a: &[char], b: &[char]) -> usize {
    changes((0..=b.len()).collect(), a, b)[b.len()]
}

fn letters(text: &str) -> Vec<char> {
    text.chars().filter(|c| *c != ' ').collect()
}

pub fn likeness(a: &str, b: &str) -> f32 {
    let (a, b) = (letters(a), letters(b));
    let size = a.len().max(b.len());
    if size == 0 {
        return 0.0;
    }
    1.0 - distance(&a, &b) as f32 / size as f32
}

pub fn alike(heard: &str, said: &str) -> bool {
    let (heard, said) = (simple(heard), simple(said));
    let words: Vec<&str> = heard.split(' ').collect();
    words.len() > 2 && said.contains(&heard) || likeness(&heard, &said) > 0.7
}

pub fn repeats(heard: &str, said: &str) -> bool {
    const SHORT: usize = 5;
    let (heard, said) = (simple(heard), simple(said));
    let (part, whole) = (letters(&heard), letters(&said));
    if part.len() < SHORT {
        return format!(" {said} ").contains(&format!(" {heard} "));
    }
    let closest = changes(vec![0; whole.len() + 1], &part, &whole).into_iter().min();
    closest.is_some_and(|closest| closest * 10 <= part.len() * 3)
}

fn bare(text: &str) -> &str {
    let mut text = text;
    for start in ["hey orryn ", "hey orin ", "hey oren ", "orryn ", "ok ", "okay ", "please ", "por favor ", "bitte "] {
        text = text.strip_prefix(start).unwrap_or(text);
    }
    for end in [" please", " orryn", " por favor", " bitte", " per favore", " s il te plait"] {
        text = text.strip_suffix(end).unwrap_or(text);
    }
    text
}

pub fn matches(text: &str, options: &[&str]) -> bool {
    let size = text.chars().count();
    options.iter().any(|option| {
        let option = simple(option);
        let least = if option.chars().count() < 6 { 1.0 } else { 0.86 };
        size.abs_diff(option.chars().count()) < 4 && likeness(text, &option) >= least
    })
}

pub fn brief(text: &str) -> bool {
    let text = simple(text);
    let text = bare(&text);
    !text.starts_with("remind me") || text.contains(" to ")
}

pub fn quick(text: &str, code: &str) -> Option<Quick> {
    let text = simple(text);
    let text = bare(&text);
    let size = text.chars().count();
    if text.is_empty() || size > 90 {
        return None;
    }
    if size > 60 {
        return orders::find(text, code).map(|(code, order)| Quick::Order(code, order));
    }
    let (first, rest): (Vec<&Phrases>, Vec<&Phrases>) = ALL.iter().partition(|p| p.code == code);
    for p in first.into_iter().chain(rest) {
        let found = if matches(text, p.time) {
            Quick::Time(p.code)
        } else if matches(text, p.date) {
            Quick::Date(p.code)
        } else if matches(text, p.battery) {
            Quick::Battery(p.code)
        } else if matches(text, p.online) {
            Quick::Online(p.code)
        } else if matches(text, p.stop) {
            Quick::Stop
        } else if matches(text, p.day) {
            Quick::Day
        } else {
            continue;
        };
        return Some(found);
    }
    if let Some((code, order)) = orders::find(text, code) {
        return Some(Quick::Order(code, order));
    }
    ALL.iter().find_map(|p| {
        p.open.iter().find_map(|(before, after)| {
            let name = text.strip_prefix(simple_edge(before).as_str())?;
            let name = name.strip_suffix(simple_edge(after).as_str())?.trim();
            installed(name).map(|app| Quick::Open(p.code, app))
        })
    })
}

fn simple_edge(text: &str) -> String {
    let core = simple(text);
    match (text.starts_with(' '), text.ends_with(' ')) {
        (true, _) => format!(" {core}"),
        (_, true) => format!("{core} "),
        _ => core,
    }
}

fn installed(name: &str) -> Option<String> {
    if name.chars().count() < 3 {
        return None;
    }
    crate::platform::voice::apps()
        .into_iter()
        .map(|app| (likeness(name, &simple(&app)), app))
        .filter(|(alike, _)| *alike >= 0.85)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, app)| app)
}

fn put(pattern: &str, value: &str) -> String {
    pattern.replace("{}", value)
}

pub fn clock(at: DateTime<Local>, code: &str) -> String {
    let pattern = match code {
        "en" => "%-I:%M %p",
        "hi" | "bn" | "ur" | "te" | "ta" | "mr" => "%-I:%M",
        "fr" => "%-H h %M",
        "zh" => "%-H点%M分",
        "ja" => "%-H時%M分",
        "ko" => "%-H시 %M분",
        _ => "%-H:%M",
    };
    at.format(pattern).to_string()
}

pub fn time(code: &str, now: DateTime<Local>) -> String {
    put(phrases(code).say_time, &clock(now, code))
}

pub fn date(code: &str, now: DateTime<Local>) -> String {
    let p = phrases(code);
    put(p.say_date, &now.format_localized(p.dates, p.place).to_string())
}

pub fn battery(code: &str, level: i32) -> String {
    put(phrases(code).say_battery, &level.to_string())
}

pub fn online(code: &str, yes: bool) -> &'static str {
    let p = phrases(code);
    if yes { p.yes } else { p.no }
}

pub fn opening(code: &str, app: &str) -> String {
    put(phrases(code).opening, app)
}

pub fn shown(code: &str) -> &'static str {
    phrases(code).shown
}

pub fn tap(code: &str) -> &'static str {
    phrases(code).tap
}

pub fn hello(code: &str) -> &'static str {
    phrases(code).hello
}

const PLANS: [&str; 44] = [
    "calendar", "schedule", "meeting", "appointment", "my day", "calendario", "agenda", "reunion", "cita",
    "calendrier", "rendez", "kalender", "termin", "besprechung", "riunione", "appuntament", "reuniao",
    "compromisso", "календар", "встреч", "расписан", "تقويم", "اجتماع", "موعد", "कैलेंडर", "मीटिंग", "日历",
    "会议", "日程", "カレンダー", "会議", "予定", "캘린더", "회의", "일정", "takvim", "toplanti", "jadwal", "rapat",
    "lich", "cuoc hop", "ক্যালেন্ডার", "মিটিং", "మీటింగ్",
];

pub fn look_up(text: &str, day: bool) -> Option<String> {
    let text = format!(" {} ", simple(text));
    if !day && !PLANS.iter().any(|word| text.contains(&format!(" {}", simple(word))) || !word.is_ascii() && text.contains(&simple(word))) {
        return None;
    }
    let now = Local::now();
    let mut facts = vec![format!("Now: {}", now.format("%A %-d %B %Y, %H:%M"))];
    if crate::platform::permissions::check("calendar") {
        let end = now + Duration::days(7);
        let found = crate::platform::calendar::events(now.timestamp_millis(), end.timestamp_millis()).ok()?;
        if found.is_empty() {
            facts.push("The calendar has nothing in the next 7 days.".into());
        }
        for event in found.iter().take(12) {
            let start = DateTime::from_timestamp_millis(event.start_ms)?.with_timezone(&Local);
            let title: String = event.title.chars().take(80).collect();
            facts.push(if event.all_day {
                format!("{}: {title} (all day)", start.format("%A %-d %B"))
            } else {
                format!("{}: {title}", start.format("%A %-d %B, %H:%M"))
            });
        }
    } else if !day {
        return None;
    }
    if day && let Some(battery) = crate::platform::status::battery() {
        facts.push(format!("Battery: {}%", battery.level));
    }
    Some(facts.join("\n"))
}

pub fn soon(now: DateTime<Local>, told: &mut Vec<(String, i64)>) -> Option<(String, DateTime<Local>)> {
    if !crate::platform::permissions::check("calendar") {
        return None;
    }
    let from = now.timestamp_millis();
    let events = crate::platform::calendar::events(from, from + 10 * 60_000).ok()?;
    told.retain(|(_, start)| *start > from - 86_400_000);
    let next = events
        .into_iter()
        .filter(|event| !event.all_day && event.start_ms >= from)
        .find(|event| !told.iter().any(|(title, start)| *title == event.title && *start == event.start_ms))?;
    let start = DateTime::from_timestamp_millis(next.start_ms)?.with_timezone(&Local);
    told.push((next.title.clone(), next.start_ms));
    (start.day() == now.day() || next.start_ms - from < 600_000).then_some((next.title, start))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn every_phrase_is_understood_as_what_it_means_in_its_language() {
        for p in &ALL {
            for (options, name) in [
                (p.time, "time"),
                (p.date, "date"),
                (p.battery, "battery"),
                (p.online, "online"),
                (p.stop, "stop"),
                (p.day, "day"),
            ] {
                for text in options {
                    let found = match quick(text, p.code) {
                        Some(Quick::Time(_)) => "time",
                        Some(Quick::Date(_)) => "date",
                        Some(Quick::Battery(_)) => "battery",
                        Some(Quick::Online(_)) => "online",
                        Some(Quick::Stop) => "stop",
                        Some(Quick::Day) => "day",
                        _ => "nothing",
                    };
                    assert_eq!(found, name, "{}: {text}", p.code);
                }
            }
        }
    }

    #[test]
    fn small_mistakes_in_hearing_are_forgiven_but_real_questions_are_not_caught() {
        for text in ["What time is it?", "wat time is it", "hey orryn what time is it please", "What's the time"] {
            assert_eq!(quick(text, "en"), Some(Quick::Time("en")), "{text}");
        }
        for text in [
            "what time is it in tokyo",
            "what time does the meeting start",
            "stop the music at ten",
            "how do i stop a process in linux",
            "open the file about batteries",
            "what is the date of the french revolution",
            "tell me about batteries",
            "hello",
            "why is the internet slow",
            "",
        ] {
            assert_eq!(quick(text, "en"), None, "{text}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn apps_open_only_by_their_own_name() {
        assert_eq!(quick("open calculator", "en"), Some(Quick::Open("en", "Calculator".into())));
        assert_eq!(quick("Öffne Safari", "de"), Some(Quick::Open("de", "Safari".into())));
        assert_eq!(quick("Calculator खोलो", "hi"), Some(Quick::Open("hi", "Calculator".into())));
        assert_eq!(quick("open the pod bay doors", "en"), None);
    }

    #[test]
    fn answers_are_in_the_language_of_the_question() {
        let at = Local.with_ymd_and_hms(2026, 12, 23, 16, 5, 0).unwrap();
        assert_eq!(time("en", at), "It's 4:05 PM.");
        assert_eq!(time("de", at), "Es ist 16:05 Uhr.");
        assert_eq!(date("en", at), "It's Wednesday, December 23.");
        assert_eq!(date("es", at), "Hoy es miércoles, 23 de diciembre.");
        assert_eq!(date("ja", at), "今日は12月23日、水曜日です。");
        for p in &ALL {
            for text in [time(p.code, at), date(p.code, at), battery(p.code, 80), opening(p.code, "Safari")] {
                assert!(!text.contains("{}"), "{text}");
            }
        }
    }

    #[test]
    fn its_own_voice_is_recognised() {
        let said = "Paris is the capital of France and its largest city. It lies on the Seine.";
        for heard in [
            "is the capital of france",
            "Paris is the capital of France and its largest citi",
            "Capital",
            "largest city it lies",
            "It lies on the sane.",
            "the",
        ] {
            assert!(repeats(heard, said), "{heard}");
        }
        for heard in ["stop", "what about germany", "and how many people live there", "no", "his"] {
            assert!(!repeats(heard, said), "{heard}");
        }
        assert!(repeats("東京には約千四百", "東京には約千四百万人が住んでいます。"));
        assert!(!repeats("大阪はどうですか", "東京には約千四百万人が住んでいます。"));
        assert!(!repeats("what is that", ""));
    }

    #[test]
    fn a_name_is_recognised_however_it_is_written() {
        assert!(alike("good morning", "Good Morning!"));
        assert!(!alike("stop", "Good morning"));
    }
}
