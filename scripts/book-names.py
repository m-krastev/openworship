#!/usr/bin/env python3
"""Writes src/db/book_names.json: what the books of the Bible are called in other languages.

    python3 scripts/book-names.py <OpenLP source>/openlp/plugins/bibles/resources/bibles_resources.sqlite

The full names come from OpenLP's list of alternative book names (OpenLP is GPL version 3 or later, as
OpenWorship is); the abbreviations below are ours. English and Bulgarian are in src/db/bibles.rs and are
not touched by this. A name is kept as the program compares it: lower case, letters and digits only.
"""
import json
import pathlib
import sqlite3
import sys

# OpenLP's language numbers (68 is a second copy of the German names).
LANGUAGES = {
    7: "ar", 24: "zh", 26: "hr", 27: "cs", 28: "da", 29: "nl", 36: "fr", 40: "de", 48: "hu", 56: "it", 68: "de",
    83: "nb", 88: "pl", 89: "pt-BR", 93: "ro", 94: "ru", 107: "sk", 110: "es", 113: "sv", 124: "tr",
}

# One line per book: OpenLP's number(s), then its names and abbreviations. With several numbers they
# are the books counted 1, 2, 3 ("9,10 samuel sam" is 1 Samuel, 1 Sam, 2 Samuel, 2 Sam).
OURS = {
    "de": """
1 1mose 1mo 1mos gen genesis
2 2mose 2mo 2mos ex exod exodus
3 3mose 3mo 3mos lev levitikus
4 4mose 4mo 4mos num numeri
5 5mose 5mo 5mos dtn dt deut deuteronomium
6 josua jos
7 richter ri
8 ruth rut
9,10 samuel sam
11,12 könige kön koenige
13,14 chronik chronika chr chron
15 esra esr
16 nehemia neh
17 ester esther est
18 hiob ijob job hi
19 psalm psalmen ps
20 sprüche sprichwörter sprüchesalomos spr
21 prediger predigersalomo kohelet pred koh
22 hoheslied hohelied hoheliedsalomos hld
23 jesaja jes
24 jeremia jer
25 klagelieder klagelied klgl
26 hesekiel ezechiel hes ez
27 daniel dan
28 hosea hos
29 joel
30 amos am
31 obadja obd ob
32 jona jon
33 micha mich mi
34 nahum nah
35 habakuk hab
36 zefanja zephanja zef zeph
37 haggai hag
38 sacharja sach
39 maleachi mal
40 matthäus matthaeus matth mat mt
41 markus mk
42 lukas luk lk
43 johannes johannesevangelium joh
44 apostelgeschichte apg
45 römer roemer röm
46,47 korinther kor
48 galater gal
49 epheser eph
50 philipper phil
51 kolosser kol
52,53 thessalonicher thess thes
54,55 timotheus tim
56 titus tit
57 philemon phlm phm
58 hebräer hebraeer hebr heb
59 jakobus jak
60,61 petrus petr pet
62,63,64 johannes joh
65 judas jud
66 offenbarung offenbarungdesjohannes offb off apk
""",
    "es": """
1 génesis gén gn
2 éxodo éx
3 levítico lev lv
4 números núm nm
5 deuteronomio deut dt
6 josué jos
7 jueces jue jc
8 rut rt
9,10 samuel sam sm s
11,12 reyes rey re r
13,14 crónicas crón cron cr
15 esdras esd
16 nehemías neh ne
17 ester est
18 job jb
19 salmos salmo sal sl
20 proverbios prov pr
21 eclesiastés ecl ec qo
22 cantares cantardeloscantares cantar cant cnt ct
23 isaías isa is
24 jeremías jer jr
25 lamentaciones lam lm
26 ezequiel ez
27 daniel dan dn
28 oseas os
29 joel jl
30 amós am
31 abdías abd ab
32 jonás jon
33 miqueas miq mi
34 nahúm nah na
35 habacuc hab
36 sofonías sof
37 hageo ageo hag ag
38 zacarías zac za
39 malaquías mal ml
40 mateo mat mt
41 marcos mar mr mc
42 lucas luc lc
43 juan jua jn
44 hechos hechosdelosapóstoles hch hech
45 romanos rom rm ro
46,47 corintios cor co
48 gálatas gál gá
49 efesios ef
50 filipenses fil flp
51 colosenses col
52,53 tesalonicenses tes ts
54,55 timoteo tim tm ti
56 tito tit tt
57 filemón flm
58 hebreos heb he
59 santiago sant stg st
60,61 pedro ped pe p
62,63,64 juan jn
65 judas jud jds
66 apocalipsis apoc ap
""",
    "fr": """
1 genèse gen gn ge
2 exode ex
3 lévitique lév lv
4 nombres nomb nb
5 deutéronome deut dt
6 josué jos
7 juges jug jg
8 ruth rut rt
9,10 samuel sam sm s
11,12 rois roi r
13,14 chroniques chron chr ch
15 esdras esd
16 néhémie néh ne
17 esther est
18 job jb
19 psaumes psaume ps
20 proverbes prov pr
21 ecclésiaste eccl ecc ec qohéleth qo
22 cantiquedescantiques cantique cant ct
23 ésaïe isaïe ésa isa és is
24 jérémie jér jr
25 lamentations lamentationsdejérémie lam lm
26 ézéchiel ézé éz
27 daniel dan dn
28 osée os
29 joël jl
30 amos am
31 abdias abd ab
32 jonas jon
33 michée mich mi
34 nahum nah na
35 habacuc hab ha
36 sophonie soph so
37 aggée agg ag
38 zacharie zach za
39 malachie mal ml
40 matthieu matt mat mt
41 marc mc
42 luc lc
43 jean jn
44 actes actesdesapôtres act ac
45 romains rom rm
46,47 corinthiens cor co
48 galates gal ga
49 éphésiens éph ép
50 philippiens phil ph
51 colossiens col
52,53 thessaloniciens thess th
54,55 timothée tim tm
56 tite tt
57 philémon philém phm
58 hébreux héb hé
59 jacques jacq jac jc
60,61 pierre pi p
62,63,64 jean jn
65 jude
66 apocalypse apoc ap
""",
    "pl": """
1 rodzaju księgarodzaju genesis 1mojżeszowa 1mojżesza 1mojż 1moj 1mj rdz
2 wyjścia księgawyjścia 2mojżeszowa 2mojżesza 2mojż 2moj 2mj wj
3 kapłańska księgakapłańska 3mojżeszowa 3mojżesza 3mojż 3moj 3mj kpł
4 liczb księgaliczb 4mojżeszowa 4mojżesza 4mojż 4moj 4mj lb
5 powtórzonegoprawa księgapowtórzonegoprawa 5mojżeszowa 5mojżesza 5mojż 5moj 5mj pwt
6 jozuego joz
7 sędziów sędz sdz
8 rut księgarut rt
9,10 samuela sam sm
11,12 królewska księgakrólewska król krl
13,14 kronik krn kron
15 ezdrasza ezdr ezd
16 nehemiasza neh ne
17 estery est
18 hioba joba hiob job hi hb
19 psalmów psalm psalmy ps
20 przysłów księgaprzysłów przypowieścisalomona przypowieści przyp prz
21 koheleta księgakoheleta kaznodzieisalomona kaznodziei kazn koh ekl
22 pieśńnadpieśniami pieśń pnp
23 izajasza izaj iz
24 jeremiasza jer jr
25 lamentacje lamentacjejeremiasza treny lam lm
26 ezechiela ez
27 daniela dan dn
28 ozeasza oz
29 joela jl
30 amosa am
31 abdiasza abd ab
32 jonasza jon
33 micheasza mich mi
34 nahuma nah na
35 habakuka hab ha
36 sofoniasza sof so
37 aggeusza agg ag
38 zachariasza zach za
39 malachiasza mal ml
40 mateusza ewangeliamateusza mat mt
41 marka ewangeliamarka mar mk
42 łukasza ewangeliałukasza łuk łk
43 jana ewangeliajana jan j
44 dziejeapostolskie dzieje dzap dz
45 rzymian rzym rz
46,47 koryntian kor
48 galatów galacjan gal ga
49 efezjan efez ef
50 filipian filip flp
51 kolosan kol
52,53 tesaloniczan tes
54,55 tymoteusza tym tm
56 tytusa tyt tt
57 filemona filem flm
58 hebrajczyków hebr hbr
59 jakuba jak jk
60,61 piotra piotr pt p
62,63,64 jana jan j
65 judy jud
66 apokalipsa apokalipsaśwjana objawienie objawieniejana apok ap obj
""",
    "pt-BR": """
1 gênesis gên gn
2 êxodo êx
3 levítico lev lv
4 números núm nm
5 deuteronômio deut dt
6 josué jos js
7 juízes juí jz
8 rute rt
9,10 samuel sam sm
11,12 reis rs
13,14 crônicas crôn cr
15 esdras esd ed
16 neemias nee ne
17 ester est et
18 jó
19 salmos salmo sal sl
20 provérbios prov pv
21 eclesiastes ecl ec
22 cânticos cânticodoscânticos cântico cantares cantaresdesalomão cant ct
23 isaías isa is
24 jeremias jer jr
25 lamentações lamentaçõesdejeremias lam lm
26 ezequiel ez
27 daniel dan dn
28 oséias oseias os
29 joel jl
30 amós am
31 obadias abdias ob
32 jonas jn
33 miquéias miqueias miq mq
34 naum na
35 habacuque hab hc
36 sofonias sof sf
37 ageu ag
38 zacarias zac zc
39 malaquias mal ml
40 mateus mat mt
41 marcos mar mc
42 lucas luc lc
43 joão jo
44 atos atosdosapóstolos at
45 romanos rom rm
46,47 coríntios cor co
48 gálatas gál gl
49 efésios ef
50 filipenses fil fp
51 colossenses col cl
52,53 tessalonicenses tess ts
54,55 timóteo tim tm
56 tito tt
57 filemom filemon flm fm
58 hebreus heb hb
59 tiago tg
60,61 pedro ped pe
62,63,64 joão jo
65 judas jud jd
66 apocalipse apoc ap
""",
    "ro": """
1 geneza facerea gen fac
2 exodul exod ieșirea ieș ex
3 leviticul lev
4 numeri numerii num
5 deuteronomul deuteronom deut
6 iosua iosuanavi ios
7 judecători judecătorii jud
8 rut
9,10 samuel sam
11,12 împărați regi împ
13,14 cronici cron
15 ezra ezr
16 neemia neem
17 estera est
18 iov
19 psalmi psalmii psalmul ps
20 proverbe proverbele pildele prov
21 eclesiastul eclesiast ecles ecl
22 cântareacântărilor cântarea cânt
23 isaia is
24 ieremia ier
25 plângeri plângerile plângerileluiieremia plâng
26 ezechiel ezec ez
27 daniel dan
28 osea os
29 ioel
30 amos am
31 obadia obad
32 iona ion
33 mica mic
34 naum
35 habacuc hab
36 țefania țef
37 hagai hag
38 zaharia zah
39 maleahi mal
40 matei mat mt
41 marcu marc mc
42 luca luc lc
43 ioan in
44 faptele fapte fapteleapostolilor
45 romani rom
46,47 corinteni cor
48 galateni gal
49 efeseni efes ef
50 filipeni filip flp
51 coloseni col
52,53 tesaloniceni tes
54,55 timotei tim
56 tit
57 filimon filim flm
58 evrei evr
59 iacov iac
60,61 petru pet
62,63,64 ioan in
65 iuda
66 apocalipsa apoc ap
""",
    "ru": """
1 бытие быт
2 исход исх
3 левит лев
4 числа числ чис
5 второзаконие втор
6 иисуснавин навин нав
7 судьи судей суд
8 руфь руф
9 1царств 1яцарств 1цар
10 2царств 2яцарств 2цар
11 3царств 3яцарств 3цар
12 4царств 4яцарств 4цар
13,14 паралипоменон япаралипоменон пар
15 ездра ездр езд
16 неемия неем
17 есфирь эсфирь есф
18 иов
19 псалтирь псалтырь псалом псалмы псал пс
20 притчи притчисоломона притч прит
21 екклесиаст екклезиаст еккл екк
22 песньпеснейсоломона песньпесней песнь песн
23 исаия исаии ис
24 иеремия иеремии иер
25 плачиеремии плач
26 иезекииль иезекииля иез
27 даниил даниила дан
28 осия осии ос
29 иоиль иоиля иоил
30 амос амоса ам
31 авдий авдия авд
32 иона ионы ион
33 михей михея мих
34 наум наума
35 аввакум аввакума авв
36 софония софонии соф
37 аггей аггея агг
38 захария захарии зах
39 малахия малахии мал
40 матфея отматфея матфей матф мат мф
41 марка отмарка марк мар мк
42 луки отлуки лука лук лк
43 иоанна отиоанна иоанн иоан ин
44 деяния деяниясвятыхапостолов деянияапостолов деян
45 римлянам кримлянам рим
46,47 коринфянам екоринфянам ккоринфянам кор
48 галатам кгалатам гал
49 ефесянам кефесянам еф
50 филиппийцам кфилиппийцам филип флп фил
51 колоссянам кколоссянам кол
52,53 фессалоникийцам ефессалоникийцам кфессалоникийцам фес сол
54,55 тимофею етимофею ктимофею тим
56 титу ктиту тит
57 филимону кфилимону филим флм
58 евреям кевреям евр
59 иакова иаков иак
60,61 петра епетра пет
62,63,64 иоанна еиоанна иоан ин
65 иуды иуда иуд
66 откровение откровениеиоаннабогослова откровениеиоанна откр отк
""",
}

COUNTED = {9: 1, 10: 2, 11: 1, 12: 2, 13: 1, 14: 2, 46: 1, 47: 2, 52: 1, 53: 2, 54: 1, 55: 2, 60: 1, 61: 2, 62: 1, 63: 2, 64: 3}


def norm(name):
    return "".join(c for c in name.lower() if c.isalnum())


def main(resources):
    out = {}

    def add(lang, book, name):
        known = out.setdefault(lang, {}).setdefault(name, book)
        if known != book:
            sys.exit(f"{lang}: {name} is both {known} and {book}")

    for lang, text in OURS.items():
        for line in text.strip().splitlines():
            books, *names = line.split()
            books = [int(b) for b in books.split(",")]
            for book in books:
                for name in names:
                    add(lang, book, f"{COUNTED[book]}{name}" if len(books) > 1 else name)

    db = sqlite3.connect(f"file:{pathlib.Path(resources).resolve()}?mode=ro", uri=True)
    rows = db.execute("SELECT language_id, book_reference_id, name FROM alternative_book_names WHERE book_reference_id <= 66 ORDER BY id")
    for language, book, name in rows:
        lang = LANGUAGES.get(language)
        if lang:
            names = out.setdefault(lang, {})
            if names.setdefault(norm(name), book) != book:
                print(f"left out: {lang} {name} ({book}), it is {names[norm(name)]}")

    target = pathlib.Path(__file__).resolve().parent.parent / "src/db/book_names.json"
    lines = []
    for lang in sorted(out):
        by_book = {}
        for name, book in out[lang].items():
            by_book.setdefault(book, []).append(name)
        body = ",\n".join(f'    "{b}": {json.dumps(" ".join(by_book[b]), ensure_ascii=False)}' for b in sorted(by_book))
        lines.append(f'  "{lang}": {{\n{body}\n  }}')
    target.write_text("{\n" + ",\n".join(lines) + "\n}\n", encoding="utf-8")
    print(f"{target}: {len(out)} languages, {sum(map(len, out.values()))} names")


main(sys.argv[1])
