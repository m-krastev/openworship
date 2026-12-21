OpenWorship for Windows (64-bit Windows 10)
===========================================

Starting
1. Unzip the whole folder to a place where it can stay, for example C:\OpenWorship.
   Keep all the files together: don't run openworship.exe from inside the zip.
2. Close OpenLP (OpenWorship works on OpenLP's own data in %APPDATA%\openlp\data), then
   double-click openworship.exe. The console opens in the browser (Chrome or Edge).
   - If Windows says "Windows protected your PC", choose More info, then Run anyway.
   - If Windows Firewall asks, allow private networks, so phones can use the remote.
3. View > Show display on screen opens the projector window. After that it opens there by
   itself whenever that screen is connected.
To stop OpenWorship: File > Quit OpenWorship.

What is in the folder
  openworship.exe        OpenWorship
  mpv.exe, vulkan-1.dll  mpv, which plays videos and song audio
  pdfium.dll             PDFium, which draws the pages of PDF presentations
  MPV-LICENSE.txt, PDFIUM-LICENSE.txt   their licences
If videos, song audio or PDF presentations say something is missing, unzip the whole package
again into the same folder as openworship.exe.
If the Media tab says mpv needs the Microsoft Visual C++ Redistributable: install
vc_redist.x64.exe from Microsoft once (https://aka.ms/vs/17/release/vc_redist.x64.exe),
then start OpenWorship again. A new Windows 10 often doesn't have it yet.

Updating: quit OpenWorship and replace these files with the new ones. Songs, Bibles, themes and
settings stay in the OpenLP data folder and are not touched.
Problems: the log is %LOCALAPPDATA%\OpenWorship\openworship.log


OpenWorship за Windows (64-битов Windows 10)
============================================

Стартиране
1. Разархивирайте цялата папка на място, където ще остане, например C:\OpenWorship.
   Дръжте всички файлове заедно: не пускайте openworship.exe от вътрешността на zip файла.
2. Затворете OpenLP (OpenWorship работи със самите данни на OpenLP в %APPDATA%\openlp\data),
   после щракнете два пъти върху openworship.exe. Пултът се отваря в браузъра (Chrome или Edge).
   - Ако Windows каже „Windows protected your PC“, изберете More info, после Run anyway.
   - Ако защитната стена на Windows попита, разрешете частните мрежи, за да работи
     дистанционното от телефон.
3. Изглед > Покажи прожекцията на екран отваря прозореца за прожекция. След това той се
   отваря там сам, когато този екран е свързан.
Спиране на OpenWorship: Файл > Изход от OpenWorship.

Какво има в папката
  openworship.exe        OpenWorship
  mpv.exe, vulkan-1.dll  mpv, който пуска видеата и аудиото към песните
  pdfium.dll             PDFium, който изчертава страниците на PDF презентациите
  MPV-LICENSE.txt, PDFIUM-LICENSE.txt   техните лицензи
Ако видеата, аудиото към песните или PDF презентациите съобщават, че нещо липсва,
разархивирайте целия пакет отново в същата папка като openworship.exe.
Ако разделът Медия съобщава, че mpv има нужда от Microsoft Visual C++ Redistributable:
инсталирайте веднъж vc_redist.x64.exe от Microsoft
(https://aka.ms/vs/17/release/vc_redist.x64.exe), после пуснете OpenWorship отново.
Нов Windows 10 често още го няма.

Обновяване: затворете OpenWorship и заменете тези файлове с новите. Песните, Библиите, темите
и настройките са в папката с данни на OpenLP и не се променят.
При проблем: дневникът е %LOCALAPPDATA%\OpenWorship\openworship.log
