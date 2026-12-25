OpenWorship for Windows (64-bit Windows 10)
===========================================

Starting
1. Unzip the whole folder to a place where it can stay, for example C:\OpenWorship.
   Keep all the files together: don't run openworship.exe from inside the zip.
2. Close OpenLP (OpenWorship works on OpenLP's own data in %APPDATA%\openlp\data), then
   double-click openworship.exe. The console opens in the browser (Chrome or Edge).
   - If Windows says "Windows protected your PC", choose More info, then Run anyway.
   - If Windows Firewall asks, allow private networks, so phones can use the remote.
3. The slides fill the second screen by themselves, at start or when a projector is connected.
   View > Show display on screen chooses another screen or opens them again.
While OpenWorship runs, its icon is next to the clock (perhaps under the ^ arrow there). Click
it to open the console.
If another program uses OpenWorship's port, it starts on the next free one: Settings > Network
access shows the addresses and lets you choose a port.
To stop OpenWorship: File > Quit OpenWorship, or right-click the icon next to the clock.

What is in the folder
  openworship.exe        OpenWorship
  openworship-projector.exe
                         shows the slides without a browser, for old computers; off until you
                         switch it on: Settings > General & Display > Light projector window
  mpv.exe, vulkan-1.dll  mpv, which plays videos and song audio
  MPV-LICENSE.txt        mpv's licence
If videos or song audio say something is missing, unzip the whole package again into the same
folder as openworship.exe.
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
3. Слайдовете сами запълват втория екран: при пускане или щом се включи проектор.
   Изглед > Покажи прожекцията на екран избира друг екран или ги отваря отново.
Докато OpenWorship работи, иконата му е до часовника (може да е скрита под стрелката ^ там).
Щракнете върху нея, за да отворите пулта.
Ако друга програма използва порта на OpenWorship, той тръгва на следващия свободен: Настройки >
Достъп от мрежата показва адресите и там можете да изберете порт.
Спиране на OpenWorship: Файл > Изход от OpenWorship или десен бутон върху иконата до часовника.

Какво има в папката
  openworship.exe        OpenWorship
  openworship-projector.exe
                         показва слайдовете без браузър, за стари компютри; изключено е, докато
                         не го включите: Настройки > Общи и екран > Лек прозорец за прожекцията
  mpv.exe, vulkan-1.dll  mpv, който пуска видеата и аудиото към песните
  MPV-LICENSE.txt        лицензът на mpv
Ако видеата или аудиото към песните съобщават, че нещо липсва, разархивирайте целия пакет
отново в същата папка като openworship.exe.
Ако разделът Медия съобщава, че mpv има нужда от Microsoft Visual C++ Redistributable:
инсталирайте веднъж vc_redist.x64.exe от Microsoft
(https://aka.ms/vs/17/release/vc_redist.x64.exe), после пуснете OpenWorship отново.
Нов Windows 10 често още го няма.

Обновяване: затворете OpenWorship и заменете тези файлове с новите. Песните, Библиите, темите
и настройките са в папката с данни на OpenLP и не се променят.
При проблем: дневникът е %LOCALAPPDATA%\OpenWorship\openworship.log
