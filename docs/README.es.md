# Projektor · Dejotaerre

**Biblioteca multimedia local, reproductor nativo para Linux y transmisión a Google Cast. Sin necesitar Jellyfin.**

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

En Arch Linux / CachyOS:

```sh
sudo pacman -S --needed base-devel rust gtk4 libadwaita mpv clang pkgconf python python-pychromecast ffmpeg git
git clone https://github.com/dejotaerre/projektor.git
cd projektor
cargo build --locked --release
python3 scripts/install.py
```

Se requieren Rust 1.92+, GTK4 4.12+ y libadwaita 1.6+. Otras distribuciones necesitan las dependencias equivalentes; todavía no se han validado. El instalador trabaja en tu usuario, sin sudo.

1. Abrí Projektor desde el menú del escritorio.
2. En Configuración → Bibliotecas, añadí carpetas y ejecutá el escaneo. Los recursos NAS deben estar montados previamente.
3. Configurá los servicios opcionales siguiendo la [guía de claves](API_KEYS.es.md).
4. Abrí una película para reproducir o elegí el icono de transmisión.

El catálogo comienza vacío. No se incluyen películas, carátulas, claves ni historial. Las capturas muestran una biblioteca de desarrollo. Se pueden visualizar colecciones existentes, pero esta versión no incorpora un asistente de migración desde Jellyfin ni crea automáticamente las sagas de una biblioteca nueva.

![Configuración](images/settings.png)

## Reproducción y TV

Espacio/clic simple: pausa; F/F11/doble clic: pantalla completa; flechas izquierda/derecha: ±10 s; con Shift: ±30 s; arriba/abajo: volumen; M: silencio; A/S: cambiar audio/subtítulos; Escape: volver.

El servidor de transmisión continúa al cerrar la ventana. Al abrirla de nuevo podés controlar la sesión. Con reproducción automática, continúa colecciones ordenadas, episodios o una película recomendada de tu biblioteca. La PC debe permanecer encendida y el NAS accesible; cerrar sesión o apagarla puede cortar la reproducción. Usa HTTP temporal en la red local, puerto 8765. No todos los TV box admiten Google Cast.

## Datos, límites y licencia

Los datos se guardan en las carpetas XDG de tu usuario: configuración, biblioteca, estado y caché de `projektor`. Las claves quedan en archivos locales con permisos restringidos, sin cifrado. No publiques configuraciones ni registros sin revisarlos.

El escaneo automático funciona mientras está abierta la aplicación. Las descargas de subtítulos pueden crear archivos junto al video si hay permisos; preservan los existentes. Se necesita espacio temporal para algunas transmisiones. Consultá los [detalles y limitaciones](../README.md).

Código original bajo [MIT](../LICENSE); dependencias e imágenes conservan sus licencias: [avisos](../THIRD_PARTY.md). La aplicación no proporciona películas ni concede derechos sobre ellas.

This product uses the TMDB API but is not endorsed or certified by TMDB.
