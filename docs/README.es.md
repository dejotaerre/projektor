# Projektor

**Tus películas, series y música en un solo lugar. Disfrutalas en Linux o transmitilas a televisores y TV boxes compatibles.**

[English](../README.md) · [Português (Brasil)](README.pt-BR.md)

> Versión preliminar, distribuida como código fuente. Probada en CachyOS con GNOME. Todavía no ofrecemos paquetes binarios.

![Inicio de Projektor](images/home.png)

## Las claves API, sin vueltas

**No necesitás claves para reproducir tus archivos.** Para aprovechar las funciones en Internet necesitás tus propias credenciales:

- **TMDB:** identificación, sinopsis, carátulas y biografías.
- **OpenSubtitles.com:** descarga automática de subtítulos disponibles con coincidencia exacta. Actualmente busca subtítulos en español.

Sin ellas funcionan la reproducción y los metadatos, imágenes y subtítulos que ya tengas localmente. No incluimos claves compartidas. No hace falta saber programar: **[seguí esta guía paso a paso](API_KEYS.es.md)**.

Los proveedores tienen sus propias condiciones y límites; una clave no garantiza resultados para todos los archivos ni descargas ilimitadas.

## Qué ofrece

Películas, series, música y videos musicales; favoritos; progreso y Seguir viendo; fichas de actores y directores; filtros por género; identificación manual; subtítulos personalizables con vista previa; preferencias y pistas recordadas por título.

Interfaz en español, inglés y portugués de Brasil. Los nuevos metadatos priorizan el idioma seleccionado y usan inglés para completar campos vacíos. El idioma del título es independiente: podés ver **Die Hard** y mantener la interfaz y sinopsis en español. Los metadatos ya importados se conservan al cambiar de idioma.

![Ficha de película](images/movie.png)

## Instalación y primeros pasos

Estos pasos son para **Arch Linux / CachyOS**. Esta versión requiere compilar: convertir el código fuente en un programa ejecutable. Todavía no hay un instalador descargable. Se requieren Rust 1.92+, GTK4 4.12+ y libadwaita 1.6+; otras distribuciones necesitan dependencias equivalentes y aún no se han validado.

Abrí **Terminal** desde el menú de aplicaciones. Pegá un comando por vez, pulsá Enter y esperá a que vuelva a aparecer el indicador para escribir antes de continuar. Si aparece un error, detenete en ese paso.

**1. Instalá las herramientas y bibliotecas** (necesitás Internet):

```sh
sudo pacman -S --needed base-devel rust gtk4 libadwaita mpv clang pkgconf python python-pychromecast ffmpeg git
```

Si pide contraseña, usá la de tu usuario de Linux; puede no mostrar caracteres mientras escribís. Revisá y confirmá la instalación de paquetes. Solo este paso necesita permisos de administrador.

**2. Descargá Projektor y entrá en su carpeta:**

```sh
git clone https://github.com/dejotaerre/projektor.git
cd projektor
```

**3. Compilá el programa:**

```sh
cargo build --locked --release
```

La primera vez descarga dependencias y puede tardar varios minutos. Esperá el mensaje `Finished` sin errores antes de seguir.

**4. Instalalo para tu usuario**, sin `sudo`:

```sh
python3 scripts/install.py
```

Debe mostrar `Installed:`. Abrí **Projektor** desde el menú de aplicaciones. Si todavía no aparece, ejecutá:

```sh
~/.local/bin/projektor
```

Conservá la carpeta descargada para futuras compilaciones. Las claves API se pegan dentro de Projektor, no en la terminal.

### Primera apertura

1. Abrí **Configuración** con el engranaje de arriba y elegí **Bibliotecas**.
2. Si querés información y carátulas automáticas desde el primer escaneo, configurá antes los servicios con la [guía de claves](API_KEYS.es.md). Es opcional.
3. Elegí el tipo de contenido, pulsá **Añadir carpeta…** y seleccioná la carpeta que contiene tus archivos. Repetí para cada carpeta. Los recursos NAS deben estar montados y accesibles desde tu administrador de archivos.
4. Pulsá **Escanear bibliotecas** para la primera carga; después el servicio detecta los videos nuevos aunque cierres la ventana. Al terminar, cerrá Configuración y abrí una película para reproducirla.
5. Para transmitir, usá el icono de transmisión y elegí un receptor compatible conectado a la misma red.

El catálogo comienza vacío. No se incluyen películas, carátulas, claves ni historial. Las capturas muestran una biblioteca de desarrollo.

![Configuración](images/settings.png)

## Menú del título y subtítulos alternativos

El menú **⋮**, tanto en la carátula como en la ficha, reúne reproducción, transmisión, visto/no visto, favoritos, identificación, información multimedia y acceso a la carpeta del archivo.

En **⋮ → Administrar subtítulos…** podés ver los existentes y buscar otros por título o versión. Elegí español, inglés, portugués de Brasil o portugués, compará las versiones y pulsá **Descargar**. **Más resultados** carga otra página. La búsqueda manual funciona aunque ya tengas subtítulos; debés comprobar que la versión elegida sincroniza con tu video.

Cada descarga usa el cupo de OpenSubtitles y añade un archivo separado junto al video, sin reemplazar los anteriores. La carpeta debe permitir escritura. Cerrá el diálogo y elegí la pista nueva al reproducir. Esta función busca y descarga alternativas; no edita el texto ni los tiempos del subtítulo.

![Administrador de subtítulos](images/subtitles.png)

## Reproducción y TV

Espacio/clic simple: pausa; F/F11/doble clic: pantalla completa; flechas izquierda/derecha: ±10 s; con Shift: ±30 s; arriba/abajo: volumen; M: silencio; A/S: cambiar audio/subtítulos; Escape: volver.

Durante la película, mové el mouse para mostrar los controles: el **icono de transmisión está arriba, junto al engranaje**. Abre la selección de dispositivo con la posición actual y las pistas compatibles preseleccionadas. La PC pausa cuando el TV confirma la reproducción; cancelar el diálogo no pausa la película. Si ya hay una transmisión activa, abre sus controles.

El servidor de transmisión continúa al cerrar la ventana. Al abrirla de nuevo podés controlar la sesión. Con reproducción automática, continúa colecciones ordenadas, episodios o una película recomendada de tu biblioteca. La PC debe permanecer encendida y el NAS accesible; cerrar sesión o apagarla puede cortar la reproducción. Usa HTTP temporal en la red local, puerto 8765. No todos los TV box admiten Google Cast.

## Datos, límites y licencia

Los datos se guardan en las carpetas XDG de tu usuario: configuración, biblioteca, estado y caché de `projektor`. Las claves quedan en archivos locales con permisos restringidos, sin cifrado. No publiques configuraciones ni registros sin revisarlos.

El escáner de videos se instala al abrir Projektor por primera vez, arranca al iniciar sesión y sigue funcionando con la ventana cerrada. Podés desactivarlo en **Configuración → Bibliotecas → Escanear en segundo plano**; el escaneo manual y la transmisión siguen disponibles. Revisa aproximadamente cada 30 segundos tras terminar la revisión anterior, espera al menos 60 segundos sin cambios en la copia y conserva el catálogo cuando el NAS está desconectado. La PC debe estar despierta y tu sesión abierta. Las carpetas de música/audio aún requieren escaneo manual. Las descargas de subtítulos pueden crear archivos junto al video si hay permisos; preservan los existentes. Se necesita espacio temporal para algunas transmisiones. Consultá los [detalles y limitaciones](../README.md).

Código original bajo [MIT](../LICENSE); dependencias e imágenes conservan sus licencias: [avisos](../THIRD_PARTY.md). La aplicación no proporciona películas ni concede derechos sobre ellas.

This product uses the TMDB API but is not endorsed or certified by TMDB.

### Calificaciones de IMDb y Rotten Tomatoes (opcional)

Se muestran separadas de TMDB: IMDb sobre 10 y Rotten Tomatoes como porcentaje de críticas positivas. Para descargarlas se usa **OMDb**, con una clave diferente de TMDB y OpenSubtitles. No hace falta para reproducir ni para ver notas ya importadas.

1. Abrí [el registro de OMDb](https://www.omdbapi.com/apikey.aspx), elegí **FREE** (actualmente 1.000 consultas diarias), ingresá tu correo y completá el formulario.
2. Seguí las instrucciones de activación del correo. No publiques la clave ni capturas donde se vea.
3. En **Configuración → Bibliotecas → Calificaciones adicionales · OMDb (opcional)** pegá la clave, pulsá **Guardar clave** y **Probar conexión**.
4. Usá **Completar calificaciones** para tu biblioteca existente. Cada tanda consulta hasta 100 títulos con identificador IMDb; repetí para bibliotecas mayores. Los resultados se reutilizan durante 30 días. Los títulos nuevos identificados consultan OMDb automáticamente si está configurado.

Si no hay puntuación, no se muestra. El contenido de OMDb tiene licencia CC BY-NC 4.0, independiente de la licencia MIT del código.

## Ayuda, estadísticas y transparencias

**F1 / ?** abre la ayuda sobre el video; **Esc, F1, ? o ×** la cierran. **Ctrl+I** muestra estadísticas compactas con barras. Podés arrastrar el encabezado y se recuerda la posición.

En **Configuración → General → Apariencia**, ayuda, estadísticas y configuración durante la reproducción tienen transparencias independientes. Se previsualizan al instante; **Guardar y aplicar** conserva los valores. Cerrar sin guardar los restaura. Desde la biblioteca, Configuración sigue opaca.

Capturas con un video de prueba generado:

![Ayuda sobre el video](images/player-help.png)
![Estadísticas de reproducción](images/player-statistics.png)

La reproducción continúa entre episodios y películas de una saga, con una recomendada al finalizar la saga. La cuenta regresiva muestra carátula, permite cancelar y dura **10 segundos por defecto**, configurable de 1 a 120 segundos. El relojito permite marcar o quitar el inicio de créditos por título. Se respeta también al transmitir; la cuenta regresiva de transmisión aparece en los controles de Projektor, no sobre el TV.

El icono de subtítulos junto al reloj abre el subtítulo externo seleccionado con **Gaupol** u otro editor configurado en **Subtítulos → Editor externo**. Projektor recarga los cambios durante reproducción local. Los subtítulos integrados deben extraerse primero. Instalación opcional en Arch/CachyOS: `sudo pacman -S gaupol`.

Para inspeccionar un MKV: **Ctrl+I → MKV · mkvinfo**. Requiere MKVToolNix (`sudo pacman -S mkvtoolnix-cli` en Arch/CachyOS); sin esa herramienta, la opción no aparece. El informe desplazable y copiable incluye la salida normal de mkvinfo en inglés, sin escanear cada fotograma. No modifica el archivo ni necesita API.
