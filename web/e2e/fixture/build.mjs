// Builds a small, synthetic OpenLP "Data" folder for the end-to-end tests: a few songs (English
// and Bulgarian, one with chords), a custom slide, a Bible with three passages (Bulgarian 1940,
// public domain), and two themes. Nothing here comes from the church's own data, so the
// screenshots stay the same whatever the real library holds, and the real OpenLP folder is never
// touched.
//
//   node e2e/fixture/build.mjs <dir>      (the folder is created; it must not exist yet)
import { DatabaseSync } from 'node:sqlite';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const cdata = (s) => `<![CDATA[${s}]]>`;
export function lyricsXml(verses) {
  const body = verses.map(([type, label, text]) => `<verse type="${type}" label="${label}">${cdata(text)}</verse>`).join('');
  return `<?xml version='1.0' encoding='UTF-8'?>\n<song version="1.0"><lyrics>${body}</lyrics></song>`;
}

export const SONGS = [
  {
    title: 'Amazing Grace',
    author: 'John Newton',
    order: 'v1 c1 v2 c1',
    ccli: '22025',
    copyright: 'Public domain',
    verses: [
      ['v', '1', 'Amazing grace, how sweet the sound\nThat saved a wretch like me'],
      ['c', '1', 'I once was lost, but now am found\nWas blind, but now I see'],
      ['v', '2', "'Twas grace that taught my heart to fear\nAnd grace my fears relieved"]
    ]
  },
  {
    title: 'Велик е Бог',
    author: 'Тест Автор',
    order: 'v1 c1 v2 c1 b1 c1',
    verses: [
      ['v', '1', 'Велик е Бог, велик е Той\nНад всичко е царят мой'],
      ['c', '1', 'Пея аз, пея аз\nСлава на Бога сега'],
      ['v', '2', 'Добър е Бог, добър е Той\nПастир е на живота мой'],
      ['b', '1', 'Свят, свят, свят\nГоспод Всемогъщ']
    ]
  },
  {
    title: 'Хвала с акорди',
    author: 'Тест Автор',
    order: '',
    verses: [
      ['v', '1', '[G]Хвалете с ра[Em]дост Божия [Am]Цар,\n[G]пейте на [D]Него с песен и [G]дар'],
      ['c', '1', '[C]Алилуя, [G]алилуя,\n[D]Слава на [G]Него']
    ]
  },
  {
    title: 'Много дълго заглавие на песен, за да проверим дали нищо не се отрязва в списъците',
    author: 'Тест Автор',
    order: '',
    verses: [
      ['v', '1', 'Един много дълъг ред с думи, който трябва да се пренесе на нов ред на екрана\nВтори ред'],
      ['v', '2', 'Трети ред\nЧетвърти ред']
    ]
  },
  ...Array.from({ length: 8 }, (_, i) => ({
    title: `Песен ${String(i + 1).padStart(2, '0')}`,
    author: 'Тест Автор',
    order: '',
    verses: [
      ['v', '1', `Песен ${i + 1}, куплет едно\nВтори ред`],
      ['v', '2', `Песен ${i + 1}, куплет две\nВтори ред`],
      ['c', '1', `Припев на песен ${i + 1}\nВтори ред`]
    ]
  }))
];

const BIBLE = {
  name: 'Тестова Библия 1940',
  books: [
    [1, 1, 'Битие', 1, [
      'В начало Бог създаде небето и земята.',
      'А земята беше пуста и неустроена; и тъмнина покриваше бездната; и Божият Дух се носеше над водата.',
      'И Бог каза: Да бъде светлина. И стана светлина.',
      'И Бог видя, че светлината беше добро; и Бог раздели светлината от тъмнината.',
      'И Бог нарече светлината Ден, а тъмнината нарече Нощ. И стана вечер, и стана утро, ден първи.'
    ], 1],
    [19, 1, 'Псалми', 23, [
      'Господ е Пастир мой; Няма да остана в нужда.',
      'На зелени пасбища ме успокоява; При тихи води ме завежда.',
      'Освежава душата ми; Води ме през прави пътеки заради името Си.',
      'Да! и в долината на мрачната сянка ако ходя Няма да се уплаша от зло; Защото Ти си с мене; Твоят жезъл и Твоята тояга, те ме утешават.',
      'Приготвяш пред мене трапеза в присъствието на неприятелите ми, Помазал си с миро главата ми; чашата ми се прелива.',
      'Наистина благост и милост ще ме следват През всичките дни на живота ми; И аз ще живея за винаги в дома Господен.'
    ], 1],
    [43, 2, 'Йоан', 3, [
      'И както Моисей издигна змията в пустинята, така трябва да бъде издигнат Човешкият Син,',
      'та всеки, който вярва в Него да има вечен живот.',
      'Защото Бог толкова възлюби света, че даде Своя Единороден Син, за да не погине ни един, който вярва в Него, но да има вечен живот.',
      'Понеже Бог не е пратил Сина на света да съди света, но за да бъде светът спасен чрез Него.',
      'Който вярва в Него не е осъден; който не вярва е вече осъден, защото не е повярвал в името на Единородния Божий Син.'
    ], 14]
  ]
};

function theme(name, over = {}) {
  return {
    background_border_color: '#000000', background_color: '#000000', background_direction: 'vertical',
    background_end_color: '#000000', background_filename: null, background_start_color: '#000000',
    background_type: 'solid', display_horizontal_align: 2, display_horizontal_align_footer: 0,
    display_slide_transition: false, display_slide_transition_type: 0, display_slide_transition_speed: 0,
    display_slide_transition_direction: 0, display_slide_transition_reverse: false,
    display_vertical_align: 1, display_vertical_align_footer: 0,
    font_footer_bold: false, font_footer_color: '#FFFFFF', font_footer_height: 108.0, font_footer_italics: false,
    font_footer_line_adjustment: 0, font_footer_letter_adjustment: 0, font_footer_location: '', font_footer_name: 'Arial',
    font_footer_outline: false, font_footer_outline_color: '#000000', font_footer_outline_size: 2, font_footer_override: false,
    font_footer_shadow: true, font_footer_shadow_color: '#000000', font_footer_shadow_size: 5, font_footer_size: 12,
    font_footer_width: 1900, font_footer_x: 10, font_footer_y: 972.0,
    font_main_bold: false, font_main_color: '#FFFFFF', font_main_height: 972.0, font_main_italics: false,
    font_main_line_adjustment: 0, font_main_letter_adjustment: 0, font_main_location: '', font_main_name: 'Arial',
    font_main_outline: false, font_main_outline_color: '#000000', font_main_outline_size: 2, font_main_override: false,
    font_main_shadow: true, font_main_shadow_color: '#000000', font_main_shadow_size: 5, font_main_size: 48,
    font_main_width: 1900, font_main_x: 10, font_main_y: 0,
    theme_name: name, background_source: null, version: 2,
    ...over
  };
}

function songsDb(file) {
  const db = new DatabaseSync(file);
  db.exec(`
    CREATE TABLE authors (id INTEGER NOT NULL, first_name VARCHAR(128), last_name VARCHAR(128), display_name VARCHAR(255) NOT NULL, PRIMARY KEY (id));
    CREATE TABLE song_books (id INTEGER NOT NULL, name VARCHAR(128) NOT NULL, publisher VARCHAR(128), PRIMARY KEY (id));
    CREATE TABLE songs (id INTEGER NOT NULL, title VARCHAR(255) NOT NULL, alternate_title VARCHAR(255), lyrics TEXT NOT NULL,
      verse_order VARCHAR(128), copyright VARCHAR(255), comments TEXT, ccli_number VARCHAR(64), theme_name VARCHAR(128),
      search_title VARCHAR(255) NOT NULL, search_lyrics TEXT NOT NULL, create_date DATETIME, last_modified DATETIME,
      "temporary" BOOLEAN, PRIMARY KEY (id));
    CREATE TABLE topics (id INTEGER NOT NULL, name VARCHAR(128) NOT NULL, PRIMARY KEY (id));
    CREATE TABLE media_files (id INTEGER NOT NULL, song_id INTEGER, file_path VARCHAR NOT NULL, type VARCHAR(64) NOT NULL,
      weight INTEGER, file_hash VARCHAR(128), PRIMARY KEY (id), FOREIGN KEY(song_id) REFERENCES songs (id));
    CREATE TABLE authors_songs (author_id INTEGER NOT NULL, song_id INTEGER NOT NULL, author_type VARCHAR(255) DEFAULT "" NOT NULL,
      PRIMARY KEY (author_id, song_id, author_type), FOREIGN KEY(author_id) REFERENCES authors (id), FOREIGN KEY(song_id) REFERENCES songs (id));
    CREATE TABLE songs_songbooks (songbook_id INTEGER NOT NULL, song_id INTEGER NOT NULL, entry VARCHAR(255) NOT NULL,
      PRIMARY KEY (songbook_id, song_id, entry), FOREIGN KEY(songbook_id) REFERENCES song_books (id), FOREIGN KEY(song_id) REFERENCES songs (id));
    CREATE TABLE songs_topics (song_id INTEGER NOT NULL, topic_id INTEGER NOT NULL, PRIMARY KEY (song_id, topic_id),
      FOREIGN KEY(song_id) REFERENCES songs (id), FOREIGN KEY(topic_id) REFERENCES topics (id));
    CREATE TABLE metadata ("key" VARCHAR(64) NOT NULL, value TEXT, PRIMARY KEY ("key"));
    CREATE INDEX ix_authors_display_name ON authors (display_name);
    CREATE INDEX ix_songs_search_title ON songs (search_title);
    CREATE INDEX ix_topics_name ON topics (name);
    INSERT INTO metadata VALUES ('version', '8');
  `);
  const authors = new Map();
  const addAuthor = db.prepare('INSERT INTO authors (id, first_name, last_name, display_name) VALUES (?, ?, ?, ?)');
  const addSong = db.prepare(`INSERT INTO songs (id, title, alternate_title, lyrics, verse_order, copyright, comments, ccli_number,
    theme_name, search_title, search_lyrics, create_date, last_modified, "temporary") VALUES (?, ?, '', ?, ?, ?, '', ?, NULL, ?, ?, ?, ?, 0)`);
  const link = db.prepare('INSERT INTO authors_songs (author_id, song_id, author_type) VALUES (?, ?, ?)');
  const when = '2026-01-01 10:00:00';
  SONGS.forEach((s, i) => {
    const id = i + 1;
    if (!authors.has(s.author)) {
      const aid = authors.size + 1;
      const parts = s.author.split(' ');
      addAuthor.run(aid, parts[0], parts.slice(1).join(' '), s.author);
      authors.set(s.author, aid);
    }
    const plain = s.verses.map((v) => v[2].replace(/\[[^\]]*\]/g, '')).join(' ').toLowerCase();
    addSong.run(id, s.title, lyricsXml(s.verses), s.order, s.copyright || '', s.ccli || '', s.title.toLowerCase() + '@', plain, when, when);
    link.run(authors.get(s.author), id, '');
  });
  db.close();
}

function customDb(file) {
  const db = new DatabaseSync(file);
  db.exec(`CREATE TABLE custom_slide (id INTEGER NOT NULL, title VARCHAR(255) NOT NULL, text TEXT NOT NULL, credits TEXT,
    theme_name VARCHAR(128), PRIMARY KEY (id));`);
  const xml = `<?xml version="1.0" encoding="utf-8"?><song version="1.0"><lyrics language="en"><verse type="custom" label="1">${cdata('Добре дошли!\nWelcome!')}</verse><verse type="custom" label="2">${cdata('Моля, изключете телефоните')}</verse></lyrics></song>`;
  db.prepare('INSERT INTO custom_slide (id, title, text, credits, theme_name) VALUES (1, ?, ?, ?, ?)').run('Обявления', xml, '', '');
  db.close();
}

function bibleDb(file) {
  const db = new DatabaseSync(file);
  db.exec(`
    CREATE TABLE metadata ("key" VARCHAR(255) NOT NULL, value VARCHAR(255), PRIMARY KEY ("key"));
    CREATE INDEX ix_metadata_key ON metadata ("key");
    CREATE TABLE book (id INTEGER NOT NULL, book_reference_id INTEGER, testament_reference_id INTEGER, name VARCHAR(50), PRIMARY KEY (id));
    CREATE INDEX ix_book_name ON book (name);
    CREATE INDEX ix_book_book_reference_id ON book (book_reference_id);
    CREATE TABLE verse (id INTEGER NOT NULL, book_id INTEGER, chapter INTEGER, verse INTEGER, text TEXT, PRIMARY KEY (id),
      FOREIGN KEY(book_id) REFERENCES book (id));
    CREATE INDEX ix_verse_chapter ON verse (chapter);
    CREATE INDEX ix_verse_book_id ON verse (book_id);
    CREATE INDEX ix_verse_verse ON verse (verse);
  `);
  const meta = db.prepare('INSERT INTO metadata VALUES (?, ?)');
  for (const [k, v] of [['version', '2'], ['language_id', '19'], ['name', BIBLE.name], ['copyright', 'Public domain'], ['permissions', ''], ['book_name_language', 'None']]) meta.run(k, v);
  const book = db.prepare('INSERT INTO book (id, book_reference_id, testament_reference_id, name) VALUES (?, ?, ?, ?)');
  const verse = db.prepare('INSERT INTO verse (id, book_id, chapter, verse, text) VALUES (?, ?, ?, ?, ?)');
  let vid = 1;
  BIBLE.books.forEach(([ref, testament, name, chapter, verses, first], i) => {
    book.run(i + 1, ref, testament, name);
    verses.forEach((text, j) => verse.run(vid++, i + 1, chapter, first + j, text));
  });
  db.close();
}

export function buildFixture(dir) {
  if (fs.existsSync(dir) && fs.readdirSync(dir).length) throw new Error(`${dir} is not empty`);
  for (const sub of ['songs', 'custom', 'bibles', 'themes/Default', 'themes/Синя тема', 'alerts', 'songusage', 'servicemanager']) {
    fs.mkdirSync(path.join(dir, sub), { recursive: true });
  }
  songsDb(path.join(dir, 'songs', 'songs.sqlite'));
  customDb(path.join(dir, 'custom', 'custom.sqlite'));
  bibleDb(path.join(dir, 'bibles', `${BIBLE.name}.sqlite`));
  fs.writeFileSync(path.join(dir, 'themes', 'Default', 'Default.json'), JSON.stringify(theme('Default')));
  fs.writeFileSync(
    path.join(dir, 'themes', 'Синя тема', 'Синя тема.json'),
    JSON.stringify(theme('Синя тема', { background_type: 'gradient', background_start_color: '#0b2a66', background_end_color: '#02081a', font_main_color: '#FFE9A8' }))
  );
  // Starting settings: English, the Default theme, no auto-opened projector window.
  fs.writeFileSync(
    path.join(dir, 'openworship_settings.json'),
    JSON.stringify({ language: 'en', default_theme: 'Default', open_on_start: false, theme_level: 'song' }, null, 2)
  );
  return dir;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const dir = process.argv[2];
  if (!dir) throw new Error('usage: node e2e/fixture/build.mjs <dir>');
  buildFixture(path.resolve(dir));
  console.log(dir);
}
