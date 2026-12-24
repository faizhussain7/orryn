use std::time::Duration;

use super::router::{likeness, matches, simple};
use crate::screen::steps::{Place, Step, Target, Way};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Media {
    Play,
    Pause,
    Next,
    Back,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Volume {
    Up,
    Down,
    Mute,
    Unmute,
    To(u8),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    Media(Media),
    Volume(Volume),
    Screen(Step),
    Timer { length: Duration, said: String, name: String },
    TimerOff,
}

struct Table {
    code: &'static str,
    louder: &'static [&'static str],
    quieter: &'static [&'static str],
    mute: &'static [&'static str],
    unmute: &'static [&'static str],
    volume: &'static [&'static str],
    play: &'static [&'static str],
    pause: &'static [&'static str],
    next: &'static [&'static str],
    back: &'static [&'static str],
    down: &'static [&'static str],
    up: &'static [&'static str],
    leave: &'static [&'static str],
    home: &'static [&'static str],
    alerts: &'static [&'static str],
    timer: &'static [&'static str],
    drop: &'static [&'static str],
    seconds: &'static [&'static str],
    minutes: &'static [&'static str],
    hours: &'static [&'static str],
    half: &'static [&'static str],
    numbers: &'static str,
    open_end: &'static [&'static str],
    done: &'static str,
    set: &'static str,
    moment: &'static str,
}

const PLUS: u32 = 1000;
const TIMES: u32 = 2000;

const ALL: [Table; 20] = [
    Table {
        code: "en",
        louder: &["volume up", "turn it up", "turn up the volume", "turn the volume up", "louder", "make it louder"],
        quieter: &["volume down", "turn it down", "turn down the volume", "turn the volume down", "quieter", "make it quieter"],
        mute: &["mute", "mute the sound", "mute the volume", "sound off"],
        unmute: &["unmute", "unmute the sound", "sound on", "turn the sound back on"],
        volume: &["volume"],
        play: &["play music", "play the music", "resume the music", "continue the music", "keep playing"],
        pause: &["pause", "pause the music", "pause music", "stop the music", "stop music", "pause the song"],
        next: &["next song", "next track", "skip this song", "skip the song", "skip this one", "play the next song"],
        back: &["previous song", "previous track", "last song", "go back a song", "play the previous song"],
        down: &["scroll down", "scroll down a bit", "scroll further down", "page down"],
        up: &["scroll up", "scroll up a bit", "scroll back up", "page up"],
        leave: &["go back", "go back a page", "back"],
        home: &["go home", "go to the home screen", "home screen", "show the home screen", "show the desktop", "go to the desktop"],
        alerts: &["open notifications", "open my notifications", "show notifications", "show my notifications", "open the notifications"],
        timer: &["timer"],
        drop: &["cancel", "stop", "remove", "delete"],
        seconds: &["second", "seconds"],
        minutes: &["minute", "minutes"],
        hours: &["hour", "hours"],
        half: &["half an hour", "half hour"],
        numbers: "a 1 an 1 one 1 two 2 three 3 four 4 five 5 six 6 seven 7 eight 8 nine 9 ten 10 eleven 11 twelve 12 thirteen 13 fourteen 14 fifteen 15 sixteen 16 seventeen 17 eighteen 18 nineteen 19 twenty 20 thirty 30 forty 40 fifty 50 sixty 60 seventy 70 eighty 80 ninety 90",
        open_end: &["and", "or", "but", "the", "a", "an", "to", "of", "in", "on", "for", "with", "because", "so", "um", "uh", "my", "is", "that", "if", "then"],
        done: "Done.",
        set: "Timer set for {}.",
        moment: "One moment.",
    },
    Table {
        code: "es",
        louder: &["sube el volumen", "mas alto", "mas volumen"],
        quieter: &["baja el volumen", "mas bajo", "menos volumen"],
        mute: &["silencia el sonido", "quita el sonido", "sin sonido"],
        unmute: &["activa el sonido", "pon el sonido"],
        volume: &["volumen"],
        play: &["pon musica", "reproduce la musica", "sigue con la musica"],
        pause: &["pausa", "pausa la musica", "para la musica"],
        next: &["siguiente cancion", "la siguiente cancion", "salta esta cancion"],
        back: &["cancion anterior", "la cancion anterior"],
        down: &["baja un poco", "desplaza hacia abajo", "desliza hacia abajo", "baja la pantalla"],
        up: &["sube un poco", "desplaza hacia arriba", "desliza hacia arriba", "sube la pantalla"],
        leave: &["vuelve atras", "atras", "ve atras", "vuelve"],
        home: &["ve al inicio", "pantalla de inicio", "ve a la pantalla de inicio", "muestra el escritorio"],
        alerts: &["abre las notificaciones", "muestra las notificaciones", "abre mis notificaciones"],
        timer: &["temporizador", "cronometro"],
        drop: &["cancela", "para", "quita", "deten"],
        seconds: &["segundo", "segundos"],
        minutes: &["minuto", "minutos"],
        hours: &["hora", "horas"],
        half: &["media hora"],
        numbers: "un 1 uno 1 una 1 dos 2 tres 3 cuatro 4 cinco 5 seis 6 siete 7 ocho 8 nueve 9 diez 10 once 11 doce 12 quince 15 veinte 20 veinticinco 25 treinta 30 cuarenta 40 cincuenta 50 sesenta 60 setenta 70 ochenta 80 noventa 90",
        open_end: &["y", "o", "pero", "el", "la", "los", "las", "un", "una", "de", "en", "con", "para", "que", "porque", "si", "mi", "a"],
        done: "Hecho.",
        set: "Temporizador de {}.",
        moment: "Un momento.",
    },
    Table {
        code: "fr",
        louder: &["monte le son", "plus fort", "augmente le volume", "monte le volume"],
        quieter: &["baisse le son", "moins fort", "baisse le volume"],
        mute: &["coupe le son", "sans le son"],
        unmute: &["remets le son", "active le son"],
        volume: &["volume"],
        play: &["mets la musique", "lance la musique", "reprends la musique"],
        pause: &["pause", "mets en pause", "arrete la musique", "pause la musique"],
        next: &["chanson suivante", "la chanson suivante", "passe cette chanson", "morceau suivant"],
        back: &["chanson precedente", "la chanson precedente", "morceau precedent"],
        down: &["fais defiler vers le bas", "defile vers le bas", "descends un peu", "descends la page"],
        up: &["fais defiler vers le haut", "defile vers le haut", "remonte un peu", "remonte la page"],
        leave: &["reviens en arriere", "retour", "retourne en arriere"],
        home: &["va a l'accueil", "ecran d'accueil", "retour a l'accueil", "affiche le bureau"],
        alerts: &["ouvre les notifications", "montre les notifications", "affiche les notifications", "ouvre mes notifications"],
        timer: &["minuteur", "minuterie", "timer"],
        drop: &["annule", "arrete", "supprime"],
        seconds: &["seconde", "secondes"],
        minutes: &["minute", "minutes"],
        hours: &["heure", "heures"],
        half: &["une demi heure", "demi heure"],
        numbers: "un 1 une 1 deux 2 trois 3 quatre 4 cinq 5 six 6 sept 7 huit 8 neuf 9 dix 10 onze 11 douze 12 treize 13 quatorze 14 quinze 15 seize 16 vingt 20 trente 30 quarante 40 cinquante 50 soixante 60",
        open_end: &["et", "ou", "mais", "le", "la", "les", "un", "une", "de", "du", "des", "a", "avec", "pour", "que", "parce", "si", "mon", "ma", "euh"],
        done: "C'est fait.",
        set: "Minuteur réglé sur {}.",
        moment: "Un instant.",
    },
    Table {
        code: "de",
        louder: &["lauter", "mach lauter", "lautstarke hoch", "mach es lauter"],
        quieter: &["leiser", "mach leiser", "lautstarke runter", "mach es leiser"],
        mute: &["stumm", "ton aus", "schalte den ton aus"],
        unmute: &["ton an", "schalte den ton an"],
        volume: &["lautstarke"],
        play: &["spiel musik", "musik weiter", "musik abspielen", "spiel weiter"],
        pause: &["pause", "musik pause", "musik stoppen", "halte die musik an"],
        next: &["nachstes lied", "nachster titel", "uberspring das lied", "nachster song"],
        back: &["voriges lied", "letztes lied", "vorheriger titel"],
        down: &["runter scrollen", "scroll runter", "scrolle runter", "nach unten scrollen", "scroll nach unten", "scrolle nach unten"],
        up: &["hoch scrollen", "scroll hoch", "scrolle hoch", "nach oben scrollen", "scroll nach oben", "scrolle nach oben"],
        leave: &["geh zurück", "gehe zurück", "zurück"],
        home: &["startbildschirm", "geh zum startbildschirm", "gehe zum startbildschirm", "zeig den desktop"],
        alerts: &["öffne die benachrichtigungen", "zeig die benachrichtigungen", "zeig mir die benachrichtigungen", "benachrichtigungen öffnen"],
        timer: &["timer", "kurzzeitwecker"],
        drop: &["abbrechen", "stopp", "stoppe", "losche", "beende", "stop"],
        seconds: &["sekunde", "sekunden"],
        minutes: &["minute", "minuten"],
        hours: &["stunde", "stunden"],
        half: &["eine halbe stunde", "halbe stunde", "halben stunde"],
        numbers: "ein 1 eine 1 einer 1 zwei 2 zwo 2 drei 3 vier 4 funf 5 sechs 6 sieben 7 acht 8 neun 9 zehn 10 elf 11 zwolf 12 funfzehn 15 zwanzig 20 funfundzwanzig 25 dreißig 30 dreissig 30 vierzig 40 funfundvierzig 45 funfzig 50 sechzig 60 siebzig 70 achtzig 80 neunzig 90",
        open_end: &["und", "oder", "aber", "der", "die", "das", "ein", "eine", "mit", "fur", "zu", "in", "auf", "weil", "wenn", "dass", "mein", "ahm"],
        done: "Erledigt.",
        set: "Timer für {} gestellt.",
        moment: "Einen Moment.",
    },
    Table {
        code: "it",
        louder: &["alza il volume", "piu forte", "alza"],
        quieter: &["abbassa il volume", "piu piano", "abbassa"],
        mute: &["togli l audio", "silenzia l audio", "disattiva l audio"],
        unmute: &["riattiva l audio", "attiva l audio"],
        volume: &["volume"],
        play: &["metti la musica", "riprendi la musica", "fai partire la musica"],
        pause: &["pausa", "metti in pausa", "ferma la musica"],
        next: &["prossima canzone", "la prossima canzone", "salta questa canzone", "brano successivo"],
        back: &["canzone precedente", "la canzone precedente", "brano precedente"],
        down: &["scorri in basso", "scorri verso il basso", "scorri giù", "vai giù"],
        up: &["scorri in alto", "scorri verso l'alto", "scorri su", "vai su"],
        leave: &["torna indietro", "vai indietro", "indietro"],
        home: &["vai alla home", "schermata home", "torna alla home", "mostra la scrivania"],
        alerts: &["apri le notifiche", "mostra le notifiche", "mostrami le notifiche"],
        timer: &["timer"],
        drop: &["annulla", "ferma", "cancella", "togli"],
        seconds: &["secondo", "secondi"],
        minutes: &["minuto", "minuti"],
        hours: &["ora", "ore"],
        half: &["mezz ora", "mezzora", "mezza ora"],
        numbers: "un 1 uno 1 una 1 due 2 tre 3 quattro 4 cinque 5 sei 6 sette 7 otto 8 nove 9 dieci 10 undici 11 dodici 12 quindici 15 venti 20 venticinque 25 trenta 30 quaranta 40 quarantacinque 45 cinquanta 50 sessanta 60 settanta 70 ottanta 80 novanta 90",
        open_end: &["e", "o", "ma", "il", "lo", "la", "i", "un", "una", "di", "a", "con", "per", "che", "se", "perche", "mio", "mia"],
        done: "Fatto.",
        set: "Timer impostato: {}.",
        moment: "Un momento.",
    },
    Table {
        code: "pt",
        louder: &["aumenta o volume", "mais alto", "aumente o volume"],
        quieter: &["abaixa o volume", "mais baixo", "diminui o volume", "abaixe o volume"],
        mute: &["tira o som", "sem som", "silencia o som"],
        unmute: &["liga o som", "volta o som"],
        volume: &["volume"],
        play: &["toca musica", "continua a musica", "toque a musica"],
        pause: &["pausa", "pausa a musica", "para a musica", "pause a musica"],
        next: &["proxima musica", "a proxima musica", "pula essa musica"],
        back: &["musica anterior", "a musica anterior"],
        down: &["role para baixo", "rola para baixo", "desça a tela", "desce um pouco"],
        up: &["role para cima", "rola para cima", "suba a tela", "sobe um pouco"],
        leave: &["volta", "volte", "volta atrás", "voltar"],
        home: &["vai para o início", "tela inicial", "vá para a tela inicial", "mostra a área de trabalho"],
        alerts: &["abre as notificações", "mostra as notificações", "abra as notificações", "mostre as notificações"],
        timer: &["temporizador", "timer", "cronometro"],
        drop: &["cancela", "cancele", "para", "remove"],
        seconds: &["segundo", "segundos"],
        minutes: &["minuto", "minutos"],
        hours: &["hora", "horas"],
        half: &["meia hora"],
        numbers: "um 1 uma 1 dois 2 duas 2 tres 3 quatro 4 cinco 5 seis 6 sete 7 oito 8 nove 9 dez 10 onze 11 doze 12 quinze 15 vinte 20 trinta 30 quarenta 40 cinquenta 50 sessenta 60 setenta 70 oitenta 80 noventa 90",
        open_end: &["e", "ou", "mas", "o", "a", "os", "as", "um", "uma", "de", "do", "da", "com", "para", "que", "porque", "se", "meu", "minha"],
        done: "Pronto.",
        set: "Temporizador de {}.",
        moment: "Um momento.",
    },
    Table {
        code: "ru",
        louder: &["громче", "сделай громче", "прибавь громкость"],
        quieter: &["тише", "сделай тише", "убавь громкость"],
        mute: &["выключи звук", "без звука"],
        unmute: &["включи звук", "верни звук"],
        volume: &["громкость"],
        play: &["включи музыку", "продолжи музыку"],
        pause: &["пауза", "поставь на паузу", "останови музыку", "выключи музыку"],
        next: &["следующая песня", "следующий трек", "включи следующую песню"],
        back: &["предыдущая песня", "предыдущий трек"],
        down: &["прокрути вниз", "листай вниз", "пролистай вниз"],
        up: &["прокрути вверх", "листай вверх", "пролистай вверх"],
        leave: &["назад", "вернись назад", "иди назад"],
        home: &["на главный экран", "домой", "главный экран", "покажи рабочий стол"],
        alerts: &["открой уведомления", "покажи уведомления"],
        timer: &["таймер"],
        drop: &["отмени", "останови", "убери", "выключи"],
        seconds: &["секунда", "секунды", "секунд", "секунду"],
        minutes: &["минута", "минуты", "минут", "минуту"],
        hours: &["час", "часа", "часов"],
        half: &["полчаса", "пол часа"],
        numbers: "один 1 одна 1 одну 1 два 2 две 2 три 3 четыре 4 пять 5 шесть 6 семь 7 восемь 8 девять 9 десять 10 одиннадцать 11 двенадцать 12 пятнадцать 15 двадцать 20 тридцать 30 сорок 40 пятьдесят 50 шестьдесят 60 семьдесят 70 восемьдесят 80 девяносто 90",
        open_end: &["и", "или", "но", "в", "на", "с", "для", "потому", "что", "если", "мой", "моя", "а", "к", "по"],
        done: "Готово.",
        set: "Таймер поставлен: {}.",
        moment: "Минутку.",
    },
    Table {
        code: "ar",
        louder: &["ارفع الصوت", "اعلى", "زد الصوت"],
        quieter: &["اخفض الصوت", "خفض الصوت", "وطي الصوت"],
        mute: &["اكتم الصوت", "اغلق الصوت"],
        unmute: &["شغل الصوت", "الغ كتم الصوت"],
        volume: &["الصوت", "صوت"],
        play: &["شغل الموسيقى", "كمل الموسيقى"],
        pause: &["اوقف الموسيقى", "وقف الموسيقى", "ايقاف مؤقت"],
        next: &["الاغنية التالية", "الاغنية الجاية"],
        back: &["الاغنية السابقة"],
        down: &["مرر لأسفل", "مرر للأسفل", "انزل لأسفل", "انزل تحت"],
        up: &["مرر لأعلى", "مرر للأعلى", "اصعد لأعلى", "اطلع فوق"],
        leave: &["ارجع", "ارجع للخلف", "رجوع"],
        home: &["الشاشة الرئيسية", "اذهب إلى الشاشة الرئيسية", "ارجع للشاشة الرئيسية"],
        alerts: &["افتح الإشعارات", "اعرض الإشعارات", "أظهر الإشعارات"],
        timer: &["مؤقت", "المؤقت", "مؤقتا", "تايمر"],
        drop: &["الغ", "الغاء", "الغي", "اوقف", "وقف"],
        seconds: &["ثانية", "ثواني", "ثوان"],
        minutes: &["دقيقة", "دقائق", "دقايق"],
        hours: &["ساعة", "ساعات"],
        half: &["نصف ساعة", "نص ساعة"],
        numbers: "واحد 1 واحدة 1 اثنين 2 اثنان 2 ثلاث 3 ثلاثة 3 اربع 4 اربعة 4 خمس 5 خمسة 5 ست 6 ستة 6 سبع 7 سبعة 7 ثمان 8 ثماني 8 ثمانية 8 تسع 9 تسعة 9 عشر 1010 عشرة 1010 عشرين 20 عشرون 20 وعشرين 1020 ثلاثين 30 ثلاثون 30 وثلاثين 1030 اربعين 40 اربعون 40 واربعين 1040 خمسين 50 خمسون 50 ستين 60 ستون 60 تسعين 90",
        open_end: &["و", "او", "لكن", "في", "على", "من", "الى", "مع", "ان", "اذا", "لان", "عن"],
        done: "تم.",
        set: "تم ضبط المؤقت على {}.",
        moment: "لحظة من فضلك.",
    },
    Table {
        code: "hi",
        louder: &["आवाज़ बढ़ाओ", "वॉल्यूम बढ़ाओ", "आवाज़ तेज़ करो"],
        quieter: &["आवाज़ कम करो", "वॉल्यूम कम करो", "आवाज़ धीमी करो"],
        mute: &["म्यूट करो", "आवाज़ बंद करो"],
        unmute: &["अनम्यूट करो", "आवाज़ चालू करो"],
        volume: &["आवाज़", "वॉल्यूम", "वॉल्यूम को"],
        play: &["गाना चलाओ", "म्यूज़िक चलाओ", "संगीत चलाओ"],
        pause: &["गाना रोको", "गाना बंद करो", "म्यूज़िक बंद करो", "पॉज़ करो"],
        next: &["अगला गाना", "अगला गाना चलाओ"],
        back: &["पिछला गाना", "पिछला गाना चलाओ"],
        down: &["नीचे स्क्रॉल करो", "नीचे करो", "नीचे जाओ", "नीचे स्क्रॉल कीजिए"],
        up: &["ऊपर स्क्रॉल करो", "ऊपर करो", "ऊपर जाओ", "ऊपर स्क्रॉल कीजिए"],
        leave: &["वापस जाओ", "पीछे जाओ", "वापस"],
        home: &["होम पर जाओ", "होम स्क्रीन", "होम स्क्रीन पर जाओ"],
        alerts: &["नोटिफिकेशन खोलो", "नोटिफिकेशन दिखाओ", "सूचनाएं दिखाओ"],
        timer: &["टाइमर"],
        drop: &["बंद", "रद्द", "रोको", "हटाओ", "कैंसिल"],
        seconds: &["सेकंड", "सेकेंड"],
        minutes: &["मिनट"],
        hours: &["घंटा", "घंटे"],
        half: &["आधा घंटा", "आधे घंटे"],
        numbers: "एक 1 दो 2 तीन 3 चार 4 पाँच 5 पांच 5 छह 6 छः 6 छे 6 सात 7 आठ 8 नौ 9 दस 10 ग्यारह 11 बारह 12 पंद्रह 15 पन्द्रह 15 बीस 20 पच्चीस 25 तीस 30 चालीस 40 पैंतालीस 45 पचास 50 साठ 60 सत्तर 70 अस्सी 80 नब्बे 90",
        open_end: &["और", "या", "लेकिन", "का", "की", "के", "को", "में", "से", "पर", "क्योंकि", "अगर", "कि", "मेरा", "मेरी"],
        done: "हो गया।",
        set: "{} का टाइमर लगा दिया।",
        moment: "एक पल।",
    },
    Table {
        code: "zh",
        louder: &["大声点", "大声一点", "调高音量", "音量调大", "声音大一点"],
        quieter: &["小声点", "小声一点", "调低音量", "音量调小", "声音小一点"],
        mute: &["静音", "关掉声音"],
        unmute: &["取消静音", "打开声音"],
        volume: &["音量", "声音"],
        play: &["播放音乐", "继续播放", "放音乐"],
        pause: &["暂停", "暂停音乐", "停止音乐", "暂停播放"],
        next: &["下一首", "下一首歌", "切歌"],
        back: &["上一首", "上一首歌"],
        down: &["向下滚动", "往下滑", "向下滑", "往下翻", "下滑"],
        up: &["向上滚动", "往上滑", "向上滑", "往上翻", "上滑"],
        leave: &["返回", "后退", "返回上一页"],
        home: &["回到主屏幕", "回主屏幕", "回到桌面", "返回桌面", "主屏幕"],
        alerts: &["打开通知", "显示通知", "打开通知栏", "看看通知"],
        timer: &["计时器", "计时", "倒计时", "定时器", "定时"],
        drop: &["取消", "停止", "关掉", "删除"],
        seconds: &["秒钟", "秒"],
        minutes: &["分钟", "分鐘", "分"],
        hours: &["个小时", "小时", "個小時", "小時"],
        half: &["半小时", "半个小时", "半個小時"],
        numbers: "一 1 二 2 两 2 兩 2 三 3 四 4 五 5 六 6 七 7 八 8 九 9 十 2000",
        open_end: &["和", "但是", "因为", "如果", "的", "跟", "然后"],
        done: "好了。",
        set: "已设置{}的计时器。",
        moment: "请稍等。",
    },
    Table {
        code: "ja",
        louder: &["音量を上げて", "音を大きくして", "もっと大きく"],
        quieter: &["音量を下げて", "音を小さくして", "もっと小さく"],
        mute: &["ミュート", "ミュートして", "音を消して"],
        unmute: &["ミュート解除", "ミュートを解除して", "音を出して"],
        volume: &["音量", "ボリューム"],
        play: &["音楽をかけて", "音楽を再生して", "再生して"],
        pause: &["一時停止", "音楽を止めて", "一時停止して"],
        next: &["次の曲", "次の曲にして", "スキップして"],
        back: &["前の曲", "前の曲にして"],
        down: &["下にスクロール", "下にスクロールして", "下へスクロール", "下へスクロールして"],
        up: &["上にスクロール", "上にスクロールして", "上へスクロール", "上へスクロールして"],
        leave: &["戻って", "前に戻って", "戻る"],
        home: &["ホームに戻って", "ホーム画面", "ホーム画面に戻って", "ホームに戻る"],
        alerts: &["通知を開いて", "通知を見せて", "通知を表示して"],
        timer: &["タイマー"],
        drop: &["止めて", "キャンセル", "消して", "解除"],
        seconds: &["秒間", "秒"],
        minutes: &["分間", "分"],
        hours: &["時間"],
        half: &["半時間"],
        numbers: "一 1 二 2 三 3 四 4 五 5 六 6 七 7 八 8 九 9 十 2000",
        open_end: &["と", "が", "の", "を", "に", "で", "けど", "から", "ので", "えっと"],
        done: "できました。",
        set: "{}のタイマーをセットしました。",
        moment: "少しお待ちください。",
    },
    Table {
        code: "ko",
        louder: &["소리 키워", "소리 키워줘", "볼륨 올려", "볼륨 올려줘", "더 크게"],
        quieter: &["소리 줄여", "소리 줄여줘", "볼륨 내려", "볼륨 내려줘", "더 작게"],
        mute: &["음소거", "음소거 해줘", "소리 꺼"],
        unmute: &["음소거 해제", "소리 켜"],
        volume: &["볼륨", "소리", "음량"],
        play: &["음악 틀어", "음악 틀어줘", "노래 틀어줘", "다시 재생"],
        pause: &["일시정지", "음악 꺼", "음악 멈춰", "노래 멈춰", "노래 꺼줘"],
        next: &["다음 노래", "다음 곡", "다음 곡 틀어줘"],
        back: &["이전 노래", "이전 곡"],
        down: &["아래로 스크롤", "아래로 스크롤해", "아래로 스크롤해줘", "아래로 내려", "아래로 내려줘"],
        up: &["위로 스크롤", "위로 스크롤해", "위로 스크롤해줘", "위로 올려", "위로 올려줘"],
        leave: &["뒤로", "뒤로 가", "뒤로 가줘"],
        home: &["홈으로", "홈으로 가", "홈 화면", "홈 화면으로 가줘"],
        alerts: &["알림 열어", "알림 열어줘", "알림 보여줘"],
        timer: &["타이머"],
        drop: &["취소", "꺼", "멈춰", "중지", "지워"],
        seconds: &["초"],
        minutes: &["분"],
        hours: &["시간"],
        half: &["삼십분", "반시간"],
        numbers: "일 1 이 2 삼 3 사 4 오 5 육 6 칠 7 팔 8 구 9 십 2000 한 1 두 2 세 3 네 4 다섯 5 여섯 6",
        open_end: &["그리고", "하지만", "근데", "그래서", "만약", "그", "음", "어"],
        done: "됐어요.",
        set: "{} 타이머를 맞췄어요.",
        moment: "잠시만요.",
    },
    Table {
        code: "tr",
        louder: &["sesi ac", "sesi yukselt", "daha yuksek"],
        quieter: &["sesi kis", "sesi azalt", "daha dusuk"],
        mute: &["sesi kapat", "sessize al"],
        unmute: &["sesi geri ac", "sessizden cikar"],
        volume: &["ses", "sesi", "ses seviyesi"],
        play: &["muzik cal", "muzigi baslat", "muzige devam et"],
        pause: &["muzigi durdur", "duraklat", "muzigi duraklat"],
        next: &["sonraki sarki", "sonraki sarkiya gec"],
        back: &["onceki sarki", "onceki sarkiya don"],
        down: &["aşağı kaydır", "aşağıya kaydır", "sayfayı aşağı kaydır"],
        up: &["yukarı kaydır", "yukarıya kaydır", "sayfayı yukarı kaydır"],
        leave: &["geri git", "geri dön", "geri"],
        home: &["ana ekrana git", "ana ekran", "ana ekrana dön", "masaüstünü göster"],
        alerts: &["bildirimleri aç", "bildirimleri göster"],
        timer: &["zamanlayici", "sayac", "zamanlayiciyi", "sayaci"],
        drop: &["iptal", "durdur", "kapat", "sil"],
        seconds: &["saniye", "saniyelik"],
        minutes: &["dakika", "dakikalik"],
        hours: &["saat", "saatlik"],
        half: &["yarim saat", "yarim saatlik"],
        numbers: "bir 1 iki 2 uc 3 dort 4 bes 5 alti 6 yedi 7 sekiz 8 dokuz 9 on 10 yirmi 20 otuz 30 kirk 40 elli 50 altmis 60 yetmis 70 seksen 80 doksan 90",
        open_end: &["ve", "veya", "ama", "ile", "icin", "cunku", "eger", "benim", "bir", "sey"],
        done: "Tamam.",
        set: "Zamanlayıcı kuruldu: {}.",
        moment: "Bir saniye.",
    },
    Table {
        code: "id",
        louder: &["naikkan volume", "besarkan volume", "lebih keras", "keraskan"],
        quieter: &["turunkan volume", "kecilkan volume", "lebih pelan", "pelankan"],
        mute: &["matikan suara", "bisukan"],
        unmute: &["nyalakan suara", "hidupkan suara"],
        volume: &["volume"],
        play: &["putar musik", "mainkan musik", "lanjutkan musik"],
        pause: &["jeda", "hentikan musik", "matikan musik", "jeda musik"],
        next: &["lagu berikutnya", "lagu selanjutnya", "lewati lagu ini"],
        back: &["lagu sebelumnya"],
        down: &["gulir ke bawah", "geser ke bawah", "scroll ke bawah"],
        up: &["gulir ke atas", "geser ke atas", "scroll ke atas"],
        leave: &["kembali", "balik"],
        home: &["ke layar utama", "layar utama", "buka layar utama", "kembali ke layar utama"],
        alerts: &["buka notifikasi", "tampilkan notifikasi", "lihat notifikasi"],
        timer: &["timer", "pewaktu", "penghitung"],
        drop: &["batalkan", "hentikan", "matikan", "hapus"],
        seconds: &["detik"],
        minutes: &["menit"],
        hours: &["jam"],
        half: &["setengah jam"],
        numbers: "satu 1 dua 2 tiga 3 empat 4 lima 5 enam 6 tujuh 7 delapan 8 sembilan 9 sepuluh 10 sebelas 11 belas 1010 puluh 2000 se 1",
        open_end: &["dan", "atau", "tapi", "di", "ke", "dari", "untuk", "dengan", "karena", "kalau", "yang"],
        done: "Selesai.",
        set: "Timer dipasang: {}.",
        moment: "Sebentar.",
    },
    Table {
        code: "vi",
        louder: &["tăng âm lượng", "to hơn", "cho to lên"],
        quieter: &["giảm âm lượng", "nhỏ hơn", "cho nhỏ lại"],
        mute: &["tắt tiếng", "tắt âm thanh"],
        unmute: &["bật tiếng", "bật âm thanh"],
        volume: &["am luong"],
        play: &["bật nhạc", "phát nhạc", "mở nhạc"],
        pause: &["tạm dừng", "dừng nhạc", "tắt nhạc"],
        next: &["bài tiếp theo", "bài kế tiếp", "chuyển bài"],
        back: &["bài trước", "quay lại bài trước"],
        down: &["cuộn xuống", "cuộn xuống dưới", "kéo xuống", "lướt xuống"],
        up: &["cuộn lên", "cuộn lên trên", "kéo lên", "lướt lên"],
        leave: &["quay lại", "trở lại", "trở về"],
        home: &["về màn hình chính", "màn hình chính", "quay về màn hình chính"],
        alerts: &["mở thông báo", "xem thông báo", "hiện thông báo"],
        timer: &["hen gio", "dem nguoc", "bo dem"],
        drop: &["huy", "tat", "dung", "xoa"],
        seconds: &["giay"],
        minutes: &["phut"],
        hours: &["tieng", "gio"],
        half: &["nua tieng", "nua gio"],
        numbers: "mot 1 hai 2 ba 3 bon 4 tu 4 nam 5 lam 5 sau 6 bay 7 tam 8 chin 9 muoi 2000",
        open_end: &["va", "hoac", "nhung", "cua", "cho", "voi", "vi", "neu", "la", "thi"],
        done: "Xong rồi.",
        set: "Đã hẹn giờ {}.",
        moment: "Chờ một chút.",
    },
    Table {
        code: "bn",
        louder: &["আওয়াজ বাড়াও", "ভলিউম বাড়াও", "শব্দ বাড়াও"],
        quieter: &["আওয়াজ কমাও", "ভলিউম কমাও", "শব্দ কমাও"],
        mute: &["মিউট করো", "আওয়াজ বন্ধ করো"],
        unmute: &["আনমিউট করো", "আওয়াজ চালু করো"],
        volume: &["ভলিউম", "আওয়াজ"],
        play: &["গান চালাও", "গান বাজাও"],
        pause: &["গান থামাও", "গান বন্ধ করো", "পজ করো"],
        next: &["পরের গান", "পরের গান চালাও"],
        back: &["আগের গান", "আগের গান চালাও"],
        down: &["নিচে স্ক্রল করো", "নিচে যাও", "নিচে নামাও"],
        up: &["উপরে স্ক্রল করো", "উপরে যাও", "উপরে ওঠাও"],
        leave: &["পিছনে যাও", "ফিরে যাও"],
        home: &["হোম স্ক্রিন", "হোমে যাও", "হোম স্ক্রিনে যাও"],
        alerts: &["নোটিফিকেশন খোলো", "নোটিফিকেশন দেখাও"],
        timer: &["টাইমার"],
        drop: &["বন্ধ", "বাতিল", "থামাও"],
        seconds: &["সেকেন্ড", "সেকেন্ডের"],
        minutes: &["মিনিট", "মিনিটের"],
        hours: &["ঘণ্টা", "ঘন্টা", "ঘণ্টার", "ঘন্টার"],
        half: &["আধা ঘণ্টা", "আধ ঘণ্টা", "আধা ঘন্টা"],
        numbers: "এক 1 দুই 2 তিন 3 চার 4 পাঁচ 5 ছয় 6 সাত 7 আট 8 নয় 9 দশ 10 এগারো 11 বারো 12 পনেরো 15 বিশ 20 কুড়ি 20 পঁচিশ 25 ত্রিশ 30 তিরিশ 30 চল্লিশ 40 পঁয়তাল্লিশ 45 পঞ্চাশ 50 ষাট 60 নব্বই 90",
        open_end: &["এবং", "আর", "বা", "কিন্তু", "যদি", "কারণ", "জন্য", "আমার", "থেকে"],
        done: "হয়ে গেছে।",
        set: "{} টাইমার দেওয়া হয়েছে।",
        moment: "এক মুহূর্ত।",
    },
    Table {
        code: "ur",
        louder: &["آواز بڑھاؤ", "آواز تیز کرو", "والیوم بڑھاؤ"],
        quieter: &["آواز کم کرو", "آواز آہستہ کرو", "والیوم کم کرو"],
        mute: &["میوٹ کرو", "آواز بند کرو"],
        unmute: &["ان میوٹ کرو", "آواز چالو کرو"],
        volume: &["آواز", "والیوم"],
        play: &["گانا چلاؤ", "میوزک چلاؤ"],
        pause: &["گانا روکو", "گانا بند کرو", "میوزک بند کرو"],
        next: &["اگلا گانا", "اگلا گانا چلاؤ"],
        back: &["پچھلا گانا", "پچھلا گانا چلاؤ"],
        down: &["نیچے سکرول کرو", "نیچے کرو", "نیچے جاؤ", "نیچے اسکرول کرو"],
        up: &["اوپر سکرول کرو", "اوپر کرو", "اوپر جاؤ", "اوپر اسکرول کرو"],
        leave: &["واپس جاؤ", "پیچھے جاؤ", "واپس"],
        home: &["ہوم سکرین", "ہوم پر جاؤ", "ہوم اسکرین پر جاؤ"],
        alerts: &["نوٹیفکیشن کھولو", "نوٹیفکیشن دکھاؤ", "اطلاعات دکھاؤ"],
        timer: &["ٹائمر"],
        drop: &["بند", "منسوخ", "روکو", "کینسل"],
        seconds: &["سیکنڈ"],
        minutes: &["منٹ"],
        hours: &["گھنٹہ", "گھنٹے"],
        half: &["آدھا گھنٹہ", "آدھے گھنٹے"],
        numbers: "ایک 1 دو 2 تین 3 چار 4 پانچ 5 چھ 6 سات 7 آٹھ 8 نو 9 دس 10 گیارہ 11 بارہ 12 پندرہ 15 بیس 20 پچیس 25 تیس 30 چالیس 40 پینتالیس 45 پچاس 50 ساٹھ 60 نوے 90",
        open_end: &["اور", "یا", "لیکن", "کا", "کی", "کے", "کو", "میں", "سے", "پر", "کیونکہ", "اگر", "کہ", "میرا", "میری"],
        done: "ہو گیا۔",
        set: "{} کا ٹائمر لگا دیا۔",
        moment: "ایک لمحہ۔",
    },
    Table {
        code: "te",
        louder: &["సౌండ్ పెంచు", "వాల్యూమ్ పెంచు", "శబ్దం పెంచు"],
        quieter: &["సౌండ్ తగ్గించు", "వాల్యూమ్ తగ్గించు", "శబ్దం తగ్గించు"],
        mute: &["మ్యూట్ చెయ్", "సౌండ్ ఆపు"],
        unmute: &["అన్‌మ్యూట్ చెయ్", "సౌండ్ ఆన్ చెయ్"],
        volume: &["వాల్యూమ్", "సౌండ్"],
        play: &["పాట పెట్టు", "మ్యూజిక్ పెట్టు", "పాటలు పెట్టు"],
        pause: &["పాట ఆపు", "మ్యూజిక్ ఆపు", "పాజ్ చెయ్"],
        next: &["తర్వాతి పాట", "నెక్స్ట్ పాట"],
        back: &["ముందు పాట", "మునుపటి పాట"],
        down: &["కిందకి స్క్రోల్ చెయ్", "కిందికి స్క్రోల్ చేయి", "కిందకి వెళ్ళు"],
        up: &["పైకి స్క్రోల్ చెయ్", "పైకి స్క్రోల్ చేయి", "పైకి వెళ్ళు"],
        leave: &["వెనక్కి వెళ్ళు", "వెనక్కి"],
        home: &["హోమ్ స్క్రీన్", "హోమ్‌కి వెళ్ళు", "హోమ్ స్క్రీన్‌కి వెళ్ళు"],
        alerts: &["నోటిఫికేషన్లు చూపించు", "నోటిఫికేషన్లు తెరువు"],
        timer: &["టైమర్"],
        drop: &["ఆపు", "రద్దు", "తీసెయ్", "క్యాన్సిల్"],
        seconds: &["సెకను", "సెకన్లు", "సెకన్ల", "సెకండ్లు"],
        minutes: &["నిమిషం", "నిమిషాలు", "నిమిషాల", "నిమిషాలకు"],
        hours: &["గంట", "గంటలు", "గంటల", "గంటకు"],
        half: &["అరగంట", "అర గంట"],
        numbers: "ఒక 1 ఒకటి 1 రెండు 2 మూడు 3 నాలుగు 4 ఐదు 5 అయిదు 5 ఆరు 6 ఏడు 7 ఎనిమిది 8 తొమ్మిది 9 పది 10 పదకొండు 11 పన్నెండు 12 పదిహేను 15 ఇరవై 20 ముప్పై 30 నలభై 40 యాభై 50 అరవై 60 తొంభై 90",
        open_end: &["మరియు", "లేదా", "కానీ", "కోసం", "అయితే", "నా", "ఎందుకంటే"],
        done: "అయిపోయింది.",
        set: "{} టైమర్ పెట్టాను.",
        moment: "ఒక్క క్షణం.",
    },
    Table {
        code: "ta",
        louder: &["சத்தத்தை கூட்டு", "ஒலியை கூட்டு", "வால்யூம் கூட்டு"],
        quieter: &["சத்தத்தை குறை", "ஒலியை குறை", "வால்யூம் குறை"],
        mute: &["மியூட் செய்", "ஒலியை அணை"],
        unmute: &["அன்மியூட் செய்", "ஒலியை இயக்கு"],
        volume: &["வால்யூம்", "ஒலி", "சத்தம்"],
        play: &["பாட்டு போடு", "இசையை இயக்கு"],
        pause: &["பாட்டை நிறுத்து", "இசையை நிறுத்து"],
        next: &["அடுத்த பாட்டு", "அடுத்த பாடல்"],
        back: &["முந்தைய பாட்டு", "முந்தைய பாடல்"],
        down: &["கீழே ஸ்க்ரோல் செய்", "கீழே போ", "கீழே நகர்த்து"],
        up: &["மேலே ஸ்க்ரோல் செய்", "மேலே போ", "மேலே நகர்த்து"],
        leave: &["பின்னால் போ", "திரும்பி போ"],
        home: &["முகப்புத் திரை", "ஹோம் ஸ்கிரீன்", "முகப்புக்கு போ"],
        alerts: &["அறிவிப்புகளை காட்டு", "அறிவிப்புகளை திற"],
        timer: &["டைமர்"],
        drop: &["நிறுத்து", "ரத்து", "நீக்கு", "கேன்சல்"],
        seconds: &["வினாடி", "வினாடிகள்", "விநாடி", "செகண்ட்"],
        minutes: &["நிமிடம்", "நிமிடங்கள்", "நிமிட", "நிமிடத்துக்கு", "நிமிஷம்"],
        hours: &["மணி நேரம்", "மணிநேரம்", "மணி"],
        half: &["அரை மணி நேரம்", "அரை மணி"],
        numbers: "ஒரு 1 ஒன்று 1 இரண்டு 2 ரெண்டு 2 மூன்று 3 மூணு 3 நான்கு 4 நாலு 4 ஐந்து 5 அஞ்சு 5 ஆறு 6 ஏழு 7 எட்டு 8 ஒன்பது 9 பத்து 10 பதினொன்று 11 பன்னிரண்டு 12 பதினைந்து 15 இருபது 20 இருபத்தைந்து 25 முப்பது 30 நாற்பது 40 நாற்பத்தைந்து 45 ஐம்பது 50 அறுபது 60 தொண்ணூறு 90",
        open_end: &["மற்றும்", "அல்லது", "ஆனால்", "என்", "எனது", "ஏனென்றால்"],
        done: "முடிந்தது.",
        set: "{} டைமர் வைத்தேன்.",
        moment: "ஒரு நிமிடம்.",
    },
    Table {
        code: "mr",
        louder: &["आवाज वाढव", "आवाज वाढवा", "व्हॉल्यूम वाढव"],
        quieter: &["आवाज कमी कर", "आवाज कमी करा", "व्हॉल्यूम कमी कर"],
        mute: &["म्यूट कर", "आवाज बंद कर"],
        unmute: &["अनम्यूट कर", "आवाज चालू कर"],
        volume: &["आवाज", "व्हॉल्यूम"],
        play: &["गाणं लाव", "गाणे लाव", "गाणी लाव"],
        pause: &["गाणं थांबव", "गाणे थांबव", "गाणं बंद कर"],
        next: &["पुढचं गाणं", "पुढचे गाणे"],
        back: &["मागचं गाणं", "मागचे गाणे"],
        down: &["खाली स्क्रोल कर", "खाली स्क्रोल करा", "खाली जा"],
        up: &["वर स्क्रोल कर", "वर स्क्रोल करा", "वर जा"],
        leave: &["मागे जा", "परत जा"],
        home: &["होम स्क्रीन", "होमवर जा", "होम स्क्रीनवर जा"],
        alerts: &["नोटिफिकेशन दाखव", "नोटिफिकेशन उघड", "सूचना दाखव"],
        timer: &["टायमर", "टाइमर"],
        drop: &["बंद", "रद्द", "थांबव"],
        seconds: &["सेकंद", "सेकंदाचा", "सेकंदांचा"],
        minutes: &["मिनिट", "मिनिटं", "मिनिटे", "मिनिटांचा", "मिनिटाचा"],
        hours: &["तास", "तासाचा", "तासांचा"],
        half: &["अर्धा तास", "अर्ध्या तासाचा"],
        numbers: "एक 1 दोन 2 तीन 3 चार 4 पाच 5 सहा 6 सात 7 आठ 8 नऊ 9 दहा 10 अकरा 11 बारा 12 पंधरा 15 वीस 20 पंचवीस 25 तीस 30 चाळीस 40 पंचेचाळीस 45 पन्नास 50 साठ 60 नव्वद 90",
        open_end: &["आणि", "किंवा", "पण", "कारण", "जर", "माझा", "माझी", "साठी"],
        done: "झालं.",
        set: "{} टायमर लावला.",
        moment: "एक क्षण.",
    },
];

fn table(code: &str) -> &'static Table {
    ALL.iter().find(|table| table.code == code).unwrap_or(&ALL[0])
}

pub fn done(code: &str) -> &'static str {
    table(code).done
}

pub fn timer_set(code: &str, said: &str) -> String {
    table(code).set.replace("{}", said)
}

pub fn moment(code: &str) -> &'static str {
    table(code).moment
}

fn joined(code: &str) -> bool {
    matches!(code, "zh" | "ja" | "ko")
}

pub fn unfinished(text: &str, code: &str) -> bool {
    let table = table(code);
    let text = simple(text);
    if joined(code) {
        return table.open_end.iter().any(|end| text.ends_with(end));
    }
    text.split(' ').next_back().is_some_and(|last| table.open_end.iter().any(|end| simple(end) == last))
}

impl Table {
    fn number(&self, word: &str) -> Option<u32> {
        if let Ok(number) = word.parse::<u32>() {
            return (number < PLUS).then_some(number);
        }
        let mut words = self.numbers.split(' ');
        while let (Some(name), Some(value)) = (words.next(), words.next()) {
            if simple(name) == word {
                return value.parse().ok();
            }
        }
        None
    }

    fn names(&self) -> impl Iterator<Item = &'static str> {
        self.numbers.split(' ').step_by(2)
    }

    fn links(&self, word: &str) -> bool {
        matches!((self.code, word), ("es" | "pt" | "it", "y" | "e"))
    }

    fn unit(&self, word: &str) -> bool {
        [self.hours, self.minutes, self.seconds].iter().any(|names| names.iter().any(|name| simple(name) == word))
    }

    fn before(&self, text: &str) -> (Option<u32>, usize) {
        let mut parts = Vec::new();
        let mut start = text.len();
        if joined(self.code) {
            loop {
                let rest = text[..start].trim_end();
                let digits = rest.chars().rev().take_while(char::is_ascii_digit).count();
                let size = if digits > 0 {
                    digits
                } else {
                    let found = self.names().filter(|name| rest.ends_with(name));
                    found.map(str::len).max().unwrap_or(0)
                };
                let from = rest.len() - size;
                match self.number(&rest[from..]).filter(|_| size > 0) {
                    Some(number) => parts.push(number),
                    None => break,
                }
                start = from;
            }
        } else {
            let mut linked = false;
            loop {
                let rest = text[..start].trim_end();
                let from = rest.rfind(' ').map_or(0, |at| at + 1);
                let word = &rest[from..];
                match self.number(word) {
                    Some(number) if !word.is_empty() => {
                        parts.push(number);
                        linked = false;
                    }
                    _ if self.links(word) && !parts.is_empty() => linked = true,
                    _ if linked && !self.unit(word) => return (None, from),
                    _ => break,
                }
                start = from;
            }
        }
        parts.reverse();
        (total(&parts), start)
    }

    fn length(&self, text: &str) -> Option<(Duration, String)> {
        for half in self.half {
            if text.contains(&simple(half)) {
                return Some((Duration::from_secs(1800), (*half).to_string()));
            }
        }
        let units = [(self.hours, 3600), (self.minutes, 60), (self.seconds, 1)];
        let (mut sum, mut from, mut to) = (0, usize::MAX, 0);
        for (names, size) in units {
            let mut best = None;
            for name in names {
                let name = simple(name);
                let mut at = 0;
                while let Some(found) = text[at..].find(&name).map(|found| found + at) {
                    at = found + name.len();
                    let whole = joined(self.code)
                        || (found == 0 || text[..found].ends_with(' '))
                            && (at == text.len() || text[at..].starts_with(' '));
                    if whole && let (Some(count), start) = self.before(&text[..found]) {
                        best = best.max(Some((at, start, count)));
                    }
                }
            }
            if let Some((end, start, count)) = best {
                sum += u64::from(count) * size;
                from = from.min(start);
                to = to.max(end);
            }
        }
        (1..=86_400).contains(&sum).then(|| (Duration::from_secs(sum), text[from..to].trim().to_string()))
    }

    fn has(&self, text: &str, words: &[&str]) -> bool {
        words.iter().any(|word| {
            let word = simple(word);
            if joined(self.code) || word.contains(' ') {
                return text.contains(&word);
            }
            text.split(' ').any(|part| part == word || word.chars().count() > 4 && likeness(part, &word) >= 0.8)
        })
    }

    fn level(&self, text: &str) -> Option<u8> {
        if !self.has(text, self.volume) || text.chars().count() > 34 || text.split(' ').count() > 7 {
            return None;
        }
        let ends = if joined(self.code) {
            (0..=text.len()).rev().filter(|at| text.is_char_boundary(*at)).collect::<Vec<_>>()
        } else {
            let gaps = text.rmatch_indices(' ').map(|(at, _)| at);
            std::iter::once(text.len()).chain(gaps).collect()
        };
        let small = |end: &usize| {
            let last = text[..*end].rsplit(' ').next().unwrap_or_default();
            !joined(self.code) && self.open_end.iter().any(|word| simple(word) == last)
        };
        let found = ends
            .into_iter()
            .filter(|end| !small(end))
            .find_map(|end| self.before(&text[..end]).0)?;
        u8::try_from(found).ok().filter(|level| *level <= 100)
    }

    fn screen(&self, text: &str) -> Option<Step> {
        let scroll = |way| Step::Scroll { way, on: Target::Focus, times: 1 };
        [
            (self.down, scroll(Way::Down)),
            (self.up, scroll(Way::Up)),
            (self.leave, Step::Go(Place::Back)),
            (self.home, Step::Go(Place::Home)),
            (self.alerts, Step::Go(Place::Notifications)),
        ]
        .into_iter()
        .find_map(|(options, step)| options.iter().any(|option| simple(option) == text).then_some(step))
    }

    fn order(&self, text: &str) -> Option<Order> {
        if let Some(step) = self.screen(text) {
            return Some(Order::Screen(step));
        }
        for (options, order) in [
            (self.louder, Order::Volume(Volume::Up)),
            (self.quieter, Order::Volume(Volume::Down)),
            (self.mute, Order::Volume(Volume::Mute)),
            (self.unmute, Order::Volume(Volume::Unmute)),
            (self.play, Order::Media(Media::Play)),
            (self.pause, Order::Media(Media::Pause)),
            (self.next, Order::Media(Media::Next)),
            (self.back, Order::Media(Media::Back)),
        ] {
            if options.iter().any(|option| simple(option) == text) {
                return Some(order);
            }
        }
        for (options, order) in [
            (self.louder, Order::Volume(Volume::Up)),
            (self.quieter, Order::Volume(Volume::Down)),
            (self.next, Order::Media(Media::Next)),
            (self.back, Order::Media(Media::Back)),
        ] {
            if matches(text, options) {
                return Some(order);
            }
        }
        if self.has(text, self.timer) {
            if let Some((length, said)) = self.length(text) {
                return Some(Order::Timer { length, said, name: String::new() });
            }
            if self.has(text, self.drop) {
                return Some(Order::TimerOff);
            }
            return None;
        }
        self.level(text).map(|level| Order::Volume(Volume::To(level)))
    }
}

fn total(parts: &[u32]) -> Option<u32> {
    let mut sum: Option<u32> = None;
    for &part in parts {
        sum = Some(match (sum, part) {
            (None, TIMES) => 10,
            (Some(old), TIMES) if old < 10 => old * 10,
            (Some(old), more) if more > PLUS && more < TIMES && old < 10 => old + more - PLUS,
            (None, first) if first < TIMES => first % PLUS,
            (Some(old), more) if more < 10 && old >= 10 && old % 10 == 0 => old + more,
            _ => return None,
        });
    }
    sum
}

fn reminder(text: &str) -> Option<Order> {
    let english = &ALL[0];
    let rest = text.strip_prefix("remind me ")?;
    let (length, said) = english.length(rest)?;
    let task = rest
        .replace(&format!("in {said}"), " ")
        .replace(&format!("after {said}"), " ");
    let task = simple(&task);
    let task = task.strip_prefix("to ").or(task.strip_prefix("about ")).unwrap_or(&task);
    (task != simple(rest)).then(|| Order::Timer { length, said, name: task.to_string() })
}

pub fn find(text: &str, code: &str) -> Option<(&'static str, Order)> {
    if let Some(order) = reminder(text) {
        return Some(("en", order));
    }
    let (first, rest): (Vec<&Table>, Vec<&Table>) = ALL.iter().partition(|table| table.code == code);
    first.into_iter().chain(rest).find_map(|table| Some((table.code, table.order(text)?)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn length(text: &str) -> Option<u64> {
        match find(&simple(text), "en") {
            Some((_, Order::Timer { length, .. })) => Some(length.as_secs()),
            _ => None,
        }
    }

    #[test]
    fn timers_are_understood_in_every_language() {
        for (text, seconds) in [
            ("set a timer for ten minutes", 600),
            ("Set a timer for twenty five minutes.", 1500),
            ("start a timer for one hour and thirty minutes", 5400),
            ("timer for 45 seconds", 45),
            ("set a timer for half an hour", 1800),
            ("pon un temporizador de cuarenta y cinco minutos", 2700),
            ("mets un minuteur de dix minutes", 600),
            ("mets un minuteur de vingt cinq minutes", 1500),
            ("stell einen timer auf fünfzehn minuten", 900),
            ("imposta un timer di cinque minuti", 300),
            ("coloca um temporizador de vinte e cinco minutos", 1500),
            ("поставь таймер на десять минут", 600),
            ("اضبط المؤقت على خمس دقائق", 300),
            ("اضبط المؤقت على خمسة عشر دقيقة", 900),
            ("दस मिनट का टाइमर लगाओ", 600),
            ("设置一个十分钟的计时器", 600),
            ("设置二十五分钟的倒计时", 1500),
            ("5分のタイマーをセットして", 300),
            ("三十分のタイマー", 1800),
            ("십 분 타이머 맞춰줘", 600),
            ("on beş dakikalık zamanlayıcı kur", 900),
            ("pasang timer dua puluh lima menit", 1500),
            ("pasang timer lima belas menit", 900),
            ("hẹn giờ hai mươi lăm phút", 1500),
            ("hẹn giờ mười phút", 600),
            ("দশ মিনিটের টাইমার দাও", 600),
            ("دس منٹ کا ٹائمر لگاؤ", 600),
            ("పది నిమిషాల టైమర్ పెట్టు", 600),
            ("பத்து நிமிட டைமர் வை", 600),
            ("दहा मिनिटांचा टायमर लाव", 600),
        ] {
            assert_eq!(length(text), Some(seconds), "{text}");
        }
    }

    #[test]
    fn doubtful_numbers_are_left_to_the_model() {
        for text in ["mets un minuteur de quatre vingt dix minutes", "how does a timer work", "what is a good timer app"] {
            assert_eq!(length(text), None, "{text}");
        }
    }

    #[test]
    fn a_reminder_keeps_what_it_is_for() {
        for text in ["remind me in ten minutes to call mom", "remind me to call mom in ten minutes"] {
            let Some(("en", Order::Timer { length, name, said })) = find(text, "en") else {
                panic!("{text}");
            };
            assert_eq!((length.as_secs(), name.as_str(), said.as_str()), (600, "call mom", "ten minutes"));
        }
        assert_eq!(find("remind me who wrote hamlet", "en"), None);
    }

    #[test]
    fn sound_and_music_follow_short_orders_only() {
        for (text, order) in [
            ("turn it up", Order::Volume(Volume::Up)),
            ("set the volume to thirty percent", Order::Volume(Volume::To(30))),
            ("volume 80", Order::Volume(Volume::To(80))),
            ("mute", Order::Volume(Volume::Mute)),
            ("unmute", Order::Volume(Volume::Unmute)),
            ("next song", Order::Media(Media::Next)),
            ("pause the music", Order::Media(Media::Pause)),
            ("cancel the timer", Order::TimerOff),
            ("音量を上げて", Order::Volume(Volume::Up)),
            ("अगला गाना", Order::Media(Media::Next)),
        ] {
            assert_eq!(find(&simple(text), "en").map(|(_, order)| order), Some(order), "{text}");
        }
        for text in ["what is the volume of a sphere", "who wrote the next song by adele", "what is music", "how loud is a jet"] {
            assert_eq!(find(&simple(text), "en"), None, "{text}");
        }
    }

    #[test]
    fn the_screen_follows_short_orders_in_every_language() {
        for table in &ALL {
            for (options, wanted) in [
                (table.down, "scroll down"),
                (table.up, "scroll up"),
                (table.leave, "back"),
                (table.home, "home"),
                (table.alerts, "notifications"),
            ] {
                for option in options {
                    match find(&simple(option), table.code) {
                        Some((code, Order::Screen(step))) => {
                            assert_eq!((code, step.to_string().as_str()), (table.code, wanted), "{option}");
                        }
                        other => panic!("{} {option} became {other:?}", table.code),
                    }
                    let quick = super::super::router::quick(option, table.code);
                    assert!(
                        matches!(quick, Some(super::super::router::Quick::Order(_, Order::Screen(_)))),
                        "{} {option} became {quick:?}",
                        table.code
                    );
                }
            }
        }
        for text in ["how do I scroll down in a list", "when should I go home", "what are notifications"] {
            assert_eq!(find(&simple(text), "en"), None, "{text}");
        }
    }

    #[test]
    fn a_hanging_word_means_the_person_is_not_done() {
        for (text, code, open) in [
            ("tell me about the", "en", true),
            ("I want to go and", "en", true),
            ("tell me about cats", "en", false),
            ("मुझे बताओ कि", "hi", true),
            ("je veux aller avec", "fr", true),
            ("今天天气怎么样", "zh", false),
        ] {
            assert_eq!(unfinished(text, code), open, "{text}");
        }
    }

    #[test]
    fn hours_and_minutes_add_up_where_a_word_joins_them() {
        assert_eq!(length("pon un temporizador de una hora y cinco minutos"), Some(3900));
        assert_eq!(length("coloca um temporizador de uma hora e dez minutos"), Some(4200));
    }

    #[test]
    fn every_table_can_answer() {
        for (at, table) in ALL.iter().enumerate() {
            assert!(table.set.contains("{}"), "{}", table.code);
            assert_eq!(table.number(&simple(table.names().next().unwrap())), Some(1), "{}", table.code);
            assert!(ALL[..at].iter().all(|other| other.code != table.code));
        }
    }
}
