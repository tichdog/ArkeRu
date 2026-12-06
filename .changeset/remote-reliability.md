---
default: minor
---

Remote locations are more reliable: SFTP reconnects after a dropped connection, idle connections are reset after sleep or a network change, interrupted SFTP downloads resume from a part file, dropped listings and downloads retry, folder listings are cached briefly, requests are limited per server, and certificate and HTTP errors name the host or status. Remote requests now log their operation and duration for diagnostics

<!-- zh-TW -->
遠端位置更可靠：SFTP 會在連線中斷後重新連線，休眠或網路變更後會重設閒置連線，中斷的 SFTP 下載會從部分檔案續傳，失敗的列表與下載會重試，資料夾列表會短暫快取，每個伺服器的請求數量受到限制，憑證與 HTTP 錯誤會顯示主機或狀態。遠端請求現在會記錄操作與耗時以便診斷

<!-- zh-CN -->
远程位置更可靠：SFTP 会在连接断开后重连，休眠或网络变化后会重置空闲连接，中断的 SFTP 下载会从部分文件续传，失败的列表与下载会重试，文件夹列表会短暂缓存，每个服务器的请求数量受到限制，证书与 HTTP 错误会显示主机或状态。远程请求现在会记录操作与耗时以便诊断

<!-- ru -->
Удаленные расположения стали надежнее: SFTP переподключается после обрыва, простаивающие соединения сбрасываются после сна или смены сети, прерванные загрузки SFTP продолжаются с частичного файла, неудачные листинги и загрузки повторяются, списки папок ненадолго кэшируются, число запросов к серверу ограничено, а ошибки сертификатов и HTTP называют хост или статус. Запросы к удаленным расположениям теперь пишут в лог операцию и ее длительность для диагностики

