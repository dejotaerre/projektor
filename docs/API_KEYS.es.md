# Configurar los servicios, paso a paso

[English](API_KEYS.md) · [Português (Brasil)](API_KEYS.pt-BR.md) · [Volver](README.es.md)


![Abrí Configuración → Bibliotecas para introducir las claves.](images/api-settings.png)

Una clave API es una credencial para que Projektor pueda pedir información a un servicio. Se obtiene en la web del proveedor y se pega una vez en la aplicación. **No necesitás programar. No es obligatoria para reproducir archivos locales.**

No publiques claves en GitHub, chats ni capturas. Si una queda expuesta, regenerala en la web del proveedor y reemplazala en Projektor.


Empezá por **TMDB**, comprobá que funciona y después configurá OpenSubtitles. Son dos servicios y dos claves diferentes. Abrí el **engranaje de arriba → Bibliotecas**. Desplazate hacia abajo si no ves Subtítulos automáticos.

La captura está en inglés; tu interfaz respeta el idioma elegido:

| En la captura | En español |
| --- | --- |
| Libraries | Bibliotecas |
| Online metadata | Metadatos en Internet |
| Automatic subtitles | Subtítulos automáticos |
| Save key | Guardar clave |
| Test connection | Probar conexión |

Hay dos pares de botones: usá **Guardar clave / Probar conexión** justo debajo de la clave que pegaste. Esperá el mensaje de conexión verificada. Después podés cerrar Configuración: para estas claves no hace falta pulsar Guardar y aplicar en General.


## TMDB: información y carátulas

1. Entrá a [The Movie Database](https://www.themoviedb.org/) y creá una cuenta o iniciá sesión. Es **TMDB, no IMDb**: este recorrido no requiere una cuenta de Amazon.
2. Abrí [Configuración de API](https://www.themoviedb.org/settings/api). Buscá **Crear** o el enlace para solicitar una clave. Los nombres pueden cambiar.
3. Leé las opciones y condiciones. Para tu biblioteca personal sin fines comerciales, elegí la opción que describa ese uso. Para un servicio comercial, consultá las condiciones correspondientes; no declares uso personal si no lo es.
4. Si aparece un formulario, completalo con datos verdaderos. Podés indicar **Projektor — biblioteca personal**, URL `https://github.com/dejotaerre/projektor`, tipo **Desktop Application**, y esta descripción: “Biblioteca multimedia personal de escritorio para identificar películas y series locales y mostrar metadatos y carátulas”. Los datos de contacto se entregan al proveedor, nunca a este repositorio. No inventes datos.
5. Al terminar, buscá **Llave API** o **Token de acceso de lectura a la API**. Projektor admite cualquiera de los dos. Copiá uno, sin espacios al principio ni al final.
6. En Projektor: **Configuración → Bibliotecas → Metadatos en Internet**. Pegalo, pulsá **Guardar clave** y luego **Probar conexión**. El campo puede vaciarse después de guardar; no significa que se haya perdido la clave.
7. Cuando aparezca la confirmación, buscá una película y abrí **⋮ → Buscar o corregir identificación**. Revisá título, año y sinopsis antes de confirmar. Las nuevas incorporaciones pueden identificarse automáticamente si la coincidencia es clara.

TMDB documenta uso gratuito no comercial con atribución; el uso comercial tiene otras condiciones. Consultá las [preguntas frecuentes oficiales](https://developer.themoviedb.org/docs/faq). Esta guía no promete precios perpetuos ni sustituye las políticas de privacidad del proveedor.

## OpenSubtitles.com: subtítulos automáticos

1. Entrá a [OpenSubtitles.com](https://www.opensubtitles.com/) y creá una cuenta o iniciá sesión. Usamos **.com**, no la antigua API de `.org`.
2. En tu perfil, buscá [**API Consumers**](https://www.opensubtitles.com/en/consumers). Si cambió el menú, seguí la [guía oficial](https://opensubtitles.tawk.help/article/getting-started).
3. Creá un consumidor para tu instalación personal de Projektor. Si solicita web o descripción, usá la URL del proyecto y explicá que descargarás subtítulos coincidentes para tu biblioteca local. Leé las condiciones y cupos antes de aceptar o contratar algo.
4. Copiá la **API key** generada. Tu contraseña de la web no es una clave API; Projektor no te pide esa contraseña.
5. En **Configuración → Bibliotecas → Subtítulos automáticos**, pegá la clave, pulsá **Guardar clave** y **Probar conexión**.
6. Abrí Projektor una vez para instalar el escáner y mantené activado **Escanear en segundo plano** en Configuración → Bibliotecas. Después podés cerrar la ventana mientras detecta archivos nuevos. Actualmente busca **subtítulos en español con coincidencia exacta**, conserva los existentes y puede guardar un archivo de subtítulos junto al video. La carpeta debe permitir escritura.

Verificar la conexión no garantiza que haya un subtítulo disponible ni cupo para descargarlo. No contrates un plan solo porque esta guía menciona la API: revisá primero qué exige actualmente el proveedor para tu uso.

## Si algo falla

- **Clave inválida:** volvé a copiar la credencial correcta, quitá espacios y guardá antes de probar.
- **Error de conexión:** revisá Internet y el mensaje del proveedor.
- **Cupo agotado:** esperá; repetir solicitudes no lo resuelve.
- **Película incorrecta:** probá título original o inglés y año; corregí la identificación manualmente.
- **No descarga subtítulos:** puede existir uno, faltar coincidencia exacta en español, no quedar cupo o faltar permiso de escritura.

Podés empezar sin claves: añadir carpetas, escanear y reproducir con tus subtítulos existentes. Los servicios se pueden configurar después, sin reinstalar.
