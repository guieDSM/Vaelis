# Vaelis — проверка вкладки / Tab route capture

## Русский

Расширение показывает домены и ошибки запросов одной вкладки Chrome, включая встроенные плееры и фреймы. Требуется Chrome 125 или новее.

### Установка и обновление

Откройте `chrome://extensions`, включите «Режим разработчика» и нажмите «Загрузить распакованное расширение». Выберите папку `tools/chrome-route-capture` рядом с приложением Vaelis. Если вы скачали отдельный ZIP, распакуйте его и выберите папку с `manifest.json`. После обновления файлов перезагрузите расширение на той же странице.

### Проверка сайта

1. **Сначала включите приём доменов в Vaelis.** В окне «Добавить исключение» выберите «Сайт / IP», укажите сайт и запустите захват связанных доменов.
2. Откройте этот сайт в Chrome, закройте DevTools и нажмите «Начать захват» в расширении. Вкладка перезагрузится. Воспроизведите проблему, например запустите плеер.
3. Откройте расширение снова. Поиск фильтрует только список на экране. Разверните «Состав передачи», чтобы проверить данные.
4. Нажмите «Завершить и передать». Через три минуты захват завершается и отправляется автоматически. В Vaelis отметьте нужные домены и сохраните выбор.
5. Если приём отключён или захват прерван, снова включите приём для того же сайта в Vaelis и нажмите «Повторить передачу». Новый захват заменит предыдущий.

### Конфиденциальность

Для наблюдения за запросами расширение подключает отладчик Chrome к выбранной вкладке. Для выявления страниц ошибок оно может проверить небольшой HTML-ответ в памяти. Полные URL, параметры, cookies и содержимое страниц не сохраняются в отчёте и не передаются. Последний отчёт хранится в сессионном хранилище Chrome. В списке видно до 500 доменов.

Расширение отправляет только на `127.0.0.1:18472` домен сайта, до 100 событий с доменом и типом ошибки, до 100 других доменов и число блокировок браузером. Блокировки браузером не считаются сетевыми ошибками.

## English

Inspect domains and request errors in one Chrome tab, including embedded players and frames. Requires Chrome 125 or later.

### Install or update

Open `chrome://extensions`, enable **Developer mode** and select **Load unpacked**. Choose `tools/chrome-route-capture` beside the Vaelis executable. For a standalone ZIP, extract it and choose the folder containing `manifest.json`. Reload the extension on the same page after updating its files.

### Check a site

1. **Enable domain capture in Vaelis first.** In **Add exception**, select **Site / IP**, enter the site and start capturing related domains.
2. Open the site in Chrome, close DevTools and click **Start capture** in the extension. The tab reloads. Reproduce the problem, for example by starting playback.
3. Reopen the extension. Search only filters the visible list. Expand **Delivery details** to review the data.
4. Click **Finish and send**. Capture also ends and sends automatically after three minutes. Review the candidates in Vaelis, select the domains you need and save.
5. If delivery fails or capture is interrupted, enable capture for the same site in Vaelis and click **Retry delivery**. Starting a new capture replaces the previous one.

### Privacy

The extension attaches the Chrome debugger to the selected tab. It may inspect a small HTML response in memory to detect error pages. Full URLs, query parameters, cookies and page content are excluded from the saved report and transmission. Chrome session storage holds the last report. The list shows up to 500 domains.

The extension sends the site domain, up to 100 domain and error pairs, up to 100 other domains and a browser block count only to `127.0.0.1:18472`. Browser blocks do not count as network errors.
