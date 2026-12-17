<p align="center"><img src="assets/icon-256.png" width="116" alt="Pinza de CrabCap con el punto de grabación"></p>

# CrabCap

CrabCap nació como un proyecto para entretenerme y seguir dándole soporte en el futuro. Lo desarrollé en Rust con ayuda de inteligencia artificial. Estoy abierto a sugerencias, críticas y comentarios, tanto buenos como malos.

**Beta 0.1.0-beta.2 para Windows x64** · Grabador de pantalla y juegos escrito en Rust. Graba en MP4 con H.264 y audio AAC usando Windows Graphics Capture, Media Foundation y WASAPI.


## Licencia

CrabCap se distribuye bajo [PolyForm Noncommercial 1.0.0](LICENSE). Permite el uso y las modificaciones para fines no comerciales. Para otros usos, solicita autorización al titular. La licencia incluye excepciones para determinadas organizaciones. Las dependencias conservan sus propias licencias.
## Instalación

En **Releases**, descarga `CrabCap-0.1.0-beta.2-Windows-x64-Setup.exe`. Abre el instalador y elige si quieres un acceso directo en el escritorio. También puedes abrir CrabCap desde Inicio. El instalador es para tu cuenta de Windows y esta beta se distribuye sin firma digital.

Usa Windows 10 versión 2004 o posterior, o Windows 11, con Media Foundation disponible. La aceleración de video depende de la GPU y del controlador.

## Primera grabación

1. Abre **Guardar en…** y elige una carpeta. La primera vez, CrabCap intenta recuperar las preferencias de MiniGrab si existen en tu cuenta.
2. Pulsa **Pantalla completa** para elegir el monitor principal o una ventana visible. Si reinicias el juego, vuelve a seleccionarlo.
3. Ajusta los FPS y los volúmenes del PC y del micrófono. El micrófono está desactivado de forma predeterminada en instalaciones nuevas.
4. Pulsa **Grabar** o el atajo que aparece debajo del botón. En una instalación nueva es **F8**. Usa la misma tecla para detener la captura.
5. Espera el aviso **Video guardado** y busca el archivo `CrabCap-*.mp4` en la carpeta elegida.

Para desinstalar, cierra CrabCap y selecciona la aplicación en Configuración de Windows → Aplicaciones. Las grabaciones y las preferencias se conservan.

## Durante la partida

Pulsa **Atajo** debajo de Grabar para elegir una sola tecla y cierra el selector. Pulsa esa tecla sin Ctrl, Alt, Mayús ni Windows para iniciar o detener. Las letras y los números también llegan al juego o al chat. Evita asignar una tecla que uses al jugar. CrabCap solicita a Windows la tecla de función elegida cuando es posible. El atajo está en pausa al editar los ajustes y al elegir la carpeta.

**Grabando** aparece cuando el motor confirma el inicio. **Detenida** indica el final de la captura. Espera a **Video guardado** antes de abrir el archivo. CrabCap puede quedarse minimizado al detenerse. Si ves **Falta la ventana**, vuelve a elegir el juego en **Ventana / juego**.

El aviso se muestra sobre el escritorio sin tomar el foco. En pantalla completa exclusiva puede quedar oculto. Prueba el modo sin bordes si quieres verlo dentro del juego.

## Ajustes recomendados

- Pulsa **Pantalla completa** o **Ventana / juego** para abrir los ajustes. Empieza con **Automática**, **Rendimiento** y **60 FPS**. Prueba 30 FPS si el juego ya ocupa toda la GPU.
- **Automática** intenta pasar la imagen como textura DXGI a Media Foundation. **Compatible** usa memoria del sistema para la imagen. Si el inicio falla, CrabCap intenta otra ruta y, como último recurso, codificación por software. El nombre del codificador aparece si Windows lo proporciona. DXGI describe el transporte de la imagen y por sí solo no confirma la aceleración de H.264.
- **Audio del PC** y **Micrófono** tienen su propio dispositivo y volumen de grabación, entre 0 y 200 %. Ajusta los niveles antes de grabar. No cambia el volumen de Windows. Las fuentes activas se mezclan en una pista estéreo, con un limitador para los picos.
- **Guardar en…** permite elegir una carpeta con permisos de escritura. CrabCap escribe ahí el archivo con terminación .partial.mp4 mientras graba y lo renombra al terminar. Espera el mensaje de guardado para abrirlo en el editor.
- **Proteger la grabación en partes de 5 minutos** es opcional. Con esta opción se crea una serie de MP4 independientes. Cada parte terminada se puede abrir aunque después se interrumpa la grabación. Un corte abrupto puede dejar inutilizable la parte en curso. El cambio entre partes depende del tiempo que tarde el controlador en iniciar el siguiente codificador. Para grabar un solo MP4, deja desmarcada la opción.
- CrabCap comprueba el espacio disponible si Windows lo informa. Avisa por debajo de 1 GiB e intenta terminar la captura al bajar de 256 MiB. Una desconexión del disco o una caída brusca del espacio pueden impedir el cierre.

## Captura y rendimiento

En **Compatible**, la opción **Reducir bordes de color en texto** está activada de forma predeterminada. El filtro toma una pequeña muestra de cada imagen y se pausa si detecta pocos fondos grises uniformes o mucho movimiento fuera de esos fondos. Puede reactivarse en menús o escenas de juego con grandes zonas neutras. Desmárcala para omitir el análisis y conservar todos los colores antes de la compresión. La opción **Automática** no aplica el filtro.

Se usa Windows Graphics Capture para el monitor principal o una ventana visible. Si la ventana cambia de tamaño, se conserva la resolución inicial con bandas cuando hagan falta. Si el codificador se atrasa, el programa da prioridad a la imagen reciente. El contador de omitidos mide intervalos de codificación perdidos. Una escena estática puede repetir imágenes aunque marque cero. El audio mantiene una cola limitada. Si se desconecta una fuente durante la grabación se muestra un aviso.

La aplicación usa Media Foundation y no necesita FFmpeg. Se admite SDR. Quedan por medir el rendimiento en juegos y la compatibilidad con HDR y otros controladores.



## Compresión y tamaño de archivo

En Ajustes de captura, Rendimiento prioriza el tamaño y Ultra conserva más detalle en movimiento. El panel calcula una estimación en GB decimales para media hora según la ventana o el monitor, los FPS y el audio. El tamaño final puede cambiar según la escena y el controlador.

Para 1080p a 60 FPS, CrabCap solicita una media de 17 Mb/s en Rendimiento y 30 Mb/s en Ultra. Ajusta la tasa según la resolución y los FPS. El promedio real puede ser mucho menor al grabar el escritorio. Las escenas con mucho movimiento pueden ocupar más espacio. CrabCap solicita tasa variable con un pico del 160 % del objetivo, hasta 100 Mb/s. Si Windows rechaza la negociación de tasa variable, vuelve a solicitar el perfil con la tasa media y el intervalo de fotogramas clave. La grabación solicita H.264 High con un fotograma clave cada segundo y, al activar el audio, AAC estéreo a 192 kb/s. Se comprime en una pasada durante la captura, sin reconvertir el MP4 al detener.

La compresión H.264 puede perder detalle. Este cambio se aplica a los videos nuevos.

## Ayuda a probar la beta

Si aparece un error, abre **Issues → New issue** y usa la plantilla de fallos. Indica el juego, tu GPU, los FPS y los pasos para reproducirlo. Oculta nombres de usuario, rutas privadas y conversaciones en cualquier captura adjunta.

## Compilar desde el código

Instala Rust estable para x64 MSVC, las herramientas de C++ de Visual Studio y el SDK de Windows. Ejecuta `cargo build --release --locked` desde la raíz. El binario se crea en `target/release/crabcap.exe`.

Para generar el instalador, usa Inno Setup 7 y ejecuta `./installer/build.ps1` en PowerShell. Si el compilador está en otra carpeta, indica su ruta mediante `-Compiler`. El script genera el instalador y su suma SHA-256 en `outputs`.

El icono de la pinza se generó para CrabCap con ayuda de IA. La ilustración original y los tamaños para Windows se encuentran en `assets`.
