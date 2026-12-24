<p align="center">
  <img src="docs/assets/readme/sag-wiki-logo.png" alt="SAG Wiki" width="96" />
</p>

<h1 align="center">SAG Wiki</h1>

<p align="center">
  <a href="README.md">English</a> · <a href="README-CN.md">简体中文</a> · <a href="README-ZH-TW.md">繁體中文</a> · <a href="README-JA.md">日本語</a> · <a href="README-KO.md">한국어</a> · <strong>Español</strong> · <a href="CHANGELOG.md">Historial de cambios</a>
</p>

<p align="center">
  <a href="https://arxiv.org/abs/2610.22588"><img alt="Artículo" src="https://img.shields.io/badge/paper-arXiv%3A2610.22588-18181b" /></a>
  <a href="https://github.com/Zleap-AI/SAG-Wiki/releases/latest"><img alt="Versión de SAG-Wiki" src="https://img.shields.io/github/v/release/Zleap-AI/SAG-Wiki?label=SAG-Wiki&amp;color=18181b" /></a>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2021-3776ab" />
  <img alt="Tauri" src="https://img.shields.io/badge/Tauri-2-339933" />
  <img alt="Svelte" src="https://img.shields.io/badge/Svelte-5-18181b" />
  <a href="LICENSE"><img alt="Licencia" src="https://img.shields.io/badge/license-MIT-18181b" /></a>
</p>

<p align="center"><strong>Plataforma gratuita y de código abierto para gestionar el conocimiento en local</strong></p>

<p align="center">Ligera y fácil de usar. Indexación rápida. Búsqueda precisa.</p>

https://github.com/user-attachments/assets/cd26e2c1-6e95-4118-b5f1-e7239befd61c

## Índice

<p align="center">
  <a href="#user-guide">Inicio rápido</a> ·
  <a href="#sources">Recopilar información</a> ·
  <a href="#writing">Leer y organizar</a> ·
  <a href="#writing-and-publishing">Escribir y publicar</a><br />
  <a href="#technology">Cómo funciona la búsqueda</a> ·
  <a href="#advanced">Uso avanzado</a> ·
  <a href="#community">Proyecto y comunidad</a>
</p>

---

<a id="user-guide"></a>

## Inicio rápido

Piensa en **Notion + Obsidian + Typora + Feedly** en una sola aplicación para organizar archivos, escribir notas en Markdown y seguir sitios web desde tu equipo.

**La indexación local no genera gastos de modelos.** El índice de texto completo se crea sin vectores ni llamadas a modelos de lenguaje. Puedes buscar por nombre o contenido sin conexión y sin clave de API.

1. [Descarga SAG Wiki para macOS o Windows](https://github.com/Zleap-AI/SAG-Wiki/releases/latest), instálalo y ábrelo.
2. Pulsa **+** junto a **Administrar carpetas** en la barra lateral y elige una carpeta. Los archivos se quedan en su ubicación original, sin subirlos a la nube.
3. Abre **Búsqueda**, selecciona **Rápido**, escribe un nombre de archivo o una frase y pulsa un resultado para leer el original.

La indexación se ejecuta en segundo plano. Puedes buscar cada archivo en cuanto se indexa. El índice se actualiza automáticamente cuando modificas los archivos.

[Documentación](https://sag-wiki.zleap.com/es/docs)

<a id="sources"></a>

## Recopilar información

### Archivos y fuentes de datos

Añade la carpeta con tus informes. En **Configuración → Fuentes de datos**, importa el plan del proyecto de Feishu y las conversaciones de Codex. Busca el nombre del proyecto para consultar las tres fuentes juntas.

- **Archivos locales** — Añade carpetas con archivos PDF, documentos de Office, libros electrónicos, Markdown y código.
- **Documentos en línea** — Conecta Notion, Feishu, Yuque o GitHub y elige qué sincronizar periódicamente.
- **Páginas web y notas** — Guarda artículos con la [extensión del navegador](https://sag-wiki.zleap.com/es/docs/web-clipper) o importa tus notas.
- **Chats y archivos de IA** — Guarda conversaciones de Claude Code y Codex en Markdown y conserva los archivos generados en su formato original.

<details>
<summary>Ver todas las fuentes y opciones de importación</summary>

| Fuente | Contenido que puedes guardar o buscar |
| --- | --- |
| Archivos locales | Markdown, PDF, Office, libros electrónicos, HTML y código. Reconocimiento de imágenes y transcripción de audio y vídeo opcionales |
| [Sitios web y RSS](https://sag-wiki.zleap.com/es/docs/subscriptions) | Suscripciones a sitios, fuentes RSS o Atom y páginas guardadas con la [extensión del navegador](https://sag-wiki.zleap.com/es/docs/web-clipper) |
| [Documentos en línea](https://sag-wiki.zleap.com/es/docs/data-sources) | Notion, Feishu, Lark, Yuque, DingTalk Docs, Tencent ima y archivos Markdown de GitHub o GitLab |
| [Notas personales](https://sag-wiki.zleap.com/es/docs/data-sources) | Evernote, Google Keep y Notas de Apple (macOS) |
| Chats y archivos de agentes | Conversaciones locales y archivos generados por Claude Code, Claude Desktop, Codex y WorkBuddy |
| [Solicitudes de API](https://sag-wiki.zleap.com/es/docs/data-source-api) y [Apify](https://sag-wiki.zleap.com/es/docs/data-source-apify) | Selecciona campos de una respuesta de API o recopila contenido web para guardarlo en Markdown |

Haz clic derecho en un espacio vacío de una carpeta y selecciona **Importar datos** para guardar allí el contenido.

<p align="center">
  <img src="docs-site/public/images/product-chat-import-en.png" alt="Selección de conversaciones de Claude Code y vista previa de archivos locales" width="860" />
</p>

[Conectar y sincronizar fuentes](https://sag-wiki.zleap.com/es/docs/data-sources) · [Programar la sincronización](https://sag-wiki.zleap.com/es/docs/data-source-scheduled-sync)

</details>

<a id="subscriptions"></a>

### Sitios web y RSS

En **Descubrir**, busca [Google AI Blog](https://sag.wiki/?lang=en#feed/ai-528209c39aae5ec7) y abre un artículo. Pulsa **Descargar** para guardar el artículo con sus imágenes o **Suscribirse** para seguir el sitio. También puedes añadir una URL de RSS o Atom en **Configuración → Fuentes de datos**.

<p align="center">
  <a href="https://blog.google/innovation-and-ai/technology/ai/google-ai-tips-2026/"><img src="docs/assets/readme/google-ai-blog-subscription-en.jpg" alt="Artículo de Google AI Blog con las opciones Descargar y Suscribirse arriba a la derecha" width="940" /></a>
</p>

Cada sitio que sigues en Descubrir tiene su propia carpeta local. Mientras está abierta, la aplicación sincroniza los artículos e imágenes cada hora. **Las descargas se conservan al cancelar la suscripción.**

<details>
<summary>Dónde se guardan los artículos</summary>

Al suscribirte a Google AI Blog, los artículos se guardan en la carpeta Documentos de esta forma.

```text
sag-wiki/
└── subscriptions/
    └── Google AI Blog/
        ├── 70 of our most helpful tips and prompts of 2026.md
        ├── Introducing EmbeddingGemma for Biomedicine.md
        └── assets/
```

Puedes abrir los artículos con cualquier editor de Markdown. Si editas uno en tu equipo, las actualizaciones se guardan en copias aparte. [Más sobre suscripciones y sincronización](https://sag-wiki.zleap.com/es/docs/subscriptions)

</details>

<a id="writing"></a>

## Leer y organizar

### Editar Markdown y guardar extractos

Selecciona un pasaje y pulsa **Extraer**. Los extractos de un mismo artículo se agrupan en una nota Markdown. Pulsa el texto resaltado para añadir comentarios sin modificar el original.

<table>
  <tr>
    <td width="50%"><img src="docs-site/public/images/product-excerpt-en.png" alt="Guardar un extracto de una guía de publicación" /></td>
    <td width="50%"><img src="docs-site/public/images/product-document-map-en.png" alt="Editar una sección en el mapa del documento" /></td>
  </tr>
  <tr>
    <td align="center">Guardar un extracto o preguntar por la selección</td>
    <td align="center">Editar títulos y texto en el mapa del documento</td>
  </tr>
</table>

Escribe `@` en el [editor visual](https://sag-wiki.zleap.com/es/docs/files) para citar un archivo o pasaje. Usa el mapa del documento para editar secciones de textos largos. Los cambios se guardan en el archivo `.md` local.

<a id="search"></a>

### Búsqueda y respuestas con IA

Usa la búsqueda rápida si recuerdas algunas palabras. Para comparar varias fuentes, configura un modelo de respuesta, selecciona la carpeta del proyecto y prueba con esta pregunta.

> ¿Por qué se retrasó la última versión? Compara las actas de las reuniones con la lista de criterios de aceptación. Enumera los problemas resueltos y cita las fuentes.

<p align="center">
  <img src="docs-site/public/images/product-search-en.png" alt="Resultados de búsqueda junto al original con las coincidencias resaltadas" width="940" />
</p>

Pulsa el número de una cita para leer el pasaje original. Al guardar una respuesta como nota, podrás consultar los extractos guardados aunque cambie la fuente.

<details>
<summary>Ver una respuesta con citas y su fuente</summary>

<p align="center">
  <img src="docs-site/public/images/product-chat-en.png" alt="Respuesta sobre el proceso de publicación con citas numeradas" width="940" />
  <img src="docs-site/public/images/product-citation-en.png" alt="Una cita abre el pasaje original en el panel lateral" width="940" />
</p>

</details>

<a id="writing-and-publishing"></a>

## Escribir y publicar

<a id="tasks"></a>

### Programar boletines e informes semanales

En **Tareas → Nueva tarea**, selecciona **Boletín**, elige tus carpetas de suscripciones y recortes y programa la tarea para los viernes a las 18:00. Prueba estas instrucciones.

> Agrupa los artículos que cubren la misma noticia esta semana. Elige las tres novedades más relevantes para desarrolladores independientes. Cita las fuentes y recomienda un artículo para leer el fin de semana.

<p align="center">
  <img src="docs-site/public/images/product-task-results-en.png" alt="Informes, boletines y resúmenes de reuniones recientes con enlaces a archivos locales" width="860" />
</p>

Cada boletín se guarda en Markdown con sus fuentes. Cambia las carpetas y las instrucciones para crear un informe semanal a partir de actas o repasar tu trabajo con los chats de agentes. [Plantillas y configuración de tareas](https://sag-wiki.zleap.com/es/docs/scheduled-tasks)

<a id="publish"></a>

### Compartir archivos y publicar sitios

Reúne los artículos en una carpeta, haz clic derecho en ella y selecciona **Publicar**. Los lectores pueden visitar el sitio o suscribirse por RSS.

<p align="center">
  <img src="docs-site/public/images/product-publish-en.png" alt="Vista previa de un blog de viajes y configuración de RSS" width="820" />
</p>

Elige entre tres [diseños de sitio](https://sag-wiki.zleap.com/es/docs/publish) para un blog de fotos, una base de conocimiento o una lista sencilla. Para enviar una copia de un artículo con imágenes, usa la opción de [compartir archivos](https://sag-wiki.zleap.com/es/docs/file-sharing).

<a id="technology"></a>

## Cómo funciona la búsqueda

SAG Wiki utiliza **SAG2, desarrollado por el equipo de Zleap**. La indexación de texto completo y la búsqueda rápida funcionan sin modelos. En la búsqueda profunda, un modelo de decisión identifica pistas en un documento para localizar pruebas en otros.

**Indexación rápida.** En la prueba MuSiQue del artículo, SAG2 indexó 11.656 pasajes en **2,36 segundos**. El índice ocupó **25,87 MiB**.

**Recuperación precisa.** En el ejemplo del retraso, SAG2 puede encontrar el número de una incidencia en un acta y usarlo para localizar el informe de pruebas y determinar qué comprobación falló.

En EnterpriseRAG-Bench, **SAG2 obtuvo el primer puesto en recuperación de documentos en los nueve tamaños de colección**. Con 511.959 documentos, los cinco primeros resultados cubrieron de media el 83,15 % de los documentos de referencia, 20,75 puntos porcentuales por encima de BM25.

En las 1.000 preguntas de MuSiQue, los diez primeros resultados de SAG2 incluyeron de media el **88,46 %** de los pasajes necesarios (Recall@10). Fue el mejor de 11 métodos y superó a SAG en 5,09 puntos porcentuales.

**Coste de los modelos.** Para esas 1.000 preguntas, SAG2 gastó 0 USD en indexación y **4,27 USD** en recuperación, **un 71,2 % menos** que los 14,85 USD de SAG en total. Ambas cifras excluyen la generación de respuestas.

<p align="center">
  <img src="docs/assets/readme/sag2-enterprise-musique-es.png" alt="SAG2 lidera las nueve pruebas por tamaño y alcanza un Recall@10 del 88,46 % en MuSiQue entre 11 métodos" width="940" />
</p>

<sub>Datos del borrador del artículo de SAG2 del 22 de diciembre. El gráfico superior muestra 500 preguntas de EnterpriseRAG-Bench. Cada línea termina en el mayor tamaño evaluado para ese método. El inferior compara los métodos que publicaron la recuperación de pasajes para 1.000 preguntas de MuSiQue.</sub>

[Descripción técnica](https://sag-wiki.zleap.com/es/docs/sag2) · [Demo](https://github.com/user-attachments/assets/bcdf9dbf-7535-41d6-bd22-bde0ea824525) · [Artículo sobre SAG2 (arXiv v2)](https://arxiv.org/abs/2610.22588) · [Experimentos y reproducción](https://github.com/Zleap-AI/SAG-Benchmark)

<a id="advanced"></a>

## Uso avanzado

<details>
<summary>Datos locales, costes y copias de seguridad</summary>

| Actividad | Datos y costes |
| --- | --- |
| Gestionar archivos, leer descargas, editar Markdown, indexar texto y usar la búsqueda rápida | Todo en local, sin modelo ni clave de API |
| Búsqueda profunda, respuestas con IA y redacción programada | Usan los modelos configurados. Los proveedores en la nube reciben las consultas, pasajes o contexto pertinentes y pueden cobrar por el uso |
| Procesamiento en la nube, intercambio de archivos y publicación web | Se sube el contenido seleccionado. Revisa la carpeta y sus subcarpetas antes de publicar |

Configura un modelo de respuesta para las preguntas y la redacción programada. Mantén activo el servicio en segundo plano para las tareas. Para cambiar de equipo, crea una copia del índice, los chats y las tareas.

[Configuración de modelos](https://sag-wiki.zleap.com/es/docs/models) · [Copias de seguridad y restauración](https://sag-wiki.zleap.com/es/docs/privacy) · [Preguntas frecuentes](https://sag-wiki.zleap.com/es/docs/faq)

</details>

<a id="agent-guide"></a>

<details>
<summary>Compartir una base de conocimiento entre Claude Code, Codex y OpenCode</summary>

La Skill de SAG permite a los agentes buscar documentos, leer las fuentes e indicar las rutas. Puedes archivar una conversación de soporte de Claude Code y consultarla luego desde Codex.

Envía estas instrucciones a **Claude Code, Codex u OpenCode**.

```text
Instala https://github.com/Zleap-AI/SAG-Wiki/blob/main/cli/skills/sag/SKILL.md y sigue sus instrucciones de configuración para el proyecto actual.
```

[Guía de integración con agentes](https://sag-wiki.zleap.com/es/docs/agents)

</details>

<details>
<summary>CLI, MCP y API HTTP</summary>

La CLI funciona por separado o comparte la configuración y el índice de la aplicación de escritorio. Instala Node.js 18 o posterior y ejecuta estos comandos en la carpeta del proyecto.

```sh
npm install -g @zleap-ai/sag
sag --version
sag add
sag check
sag --fast "proceso de publicación" .
```

El [paquete de npm](https://www.npmjs.com/package/@zleap-ai/sag) incluye binarios para macOS (Apple Silicon e Intel), Windows x64 y Linux (ARM64 y x86_64). Para la búsqueda profunda, configura un modelo de decisión e introduce la clave en la terminal. Con MCP o la API HTTP puedes limitar cada proyecto a ciertas carpetas.

[Instalar la Skill](cli/skills/sag/references/setup.md#first-use-setup) · [Referencia de la CLI](https://sag-wiki.zleap.com/es/docs/cli) · [Configurar MCP](https://sag-wiki.zleap.com/es/docs/mcp-guide) · [API HTTP](https://sag-wiki.zleap.com/es/docs/api-guide)

</details>

<a id="linux-guide"></a>

<details>
<summary>Despliegue en Linux y NAS</summary>

Ejecuta el servicio web de la CLI en Linux para acceder a la base de conocimiento desde el navegador.

Instala Node.js 18 o posterior y npm. Ejecuta los comandos y abre en el mismo equipo la dirección que muestra `sag api status`. El puerto predeterminado es `24681`.

```sh
npm install -g @zleap-ai/sag
sag --version
sag api web start --host 127.0.0.1
sag api status
```

Antes de conectarte desde otro dispositivo, consulta la [guía del servicio web](https://sag-wiki.zleap.com/es/docs/remote-access), establece un código de acceso y revisa qué redes pueden acceder. En las instalaciones nuevas de Linux, el código de acceso está desactivado de forma predeterminada.

Si usas un NAS, guarda allí los archivos originales y deja los datos de la aplicación y el índice SQLite en el disco local del servidor. Para bibliotecas existentes, sigue la guía de migración para evitar abrir una carpeta vacía.

</details>

<a id="developer-guide"></a>

<details>
<summary>Ejecutar la aplicación desde el código fuente</summary>

Consulta la [guía de desarrollo](docs/en/development.md) para configurar Node.js, Rust y las dependencias del sistema. Luego ejecuta los siguientes comandos.

```sh
git clone https://github.com/Zleap-AI/SAG-Wiki.git
cd SAG-Wiki
npm ci
npm run tauri dev
```

Usa `npm run check` para comprobar los tipos y `npm test` para las pruebas. La indexación, la búsqueda y las respuestas están en `core/`, la interfaz en `src/` y la CLI y la Skill en `cli/`.

[Arquitectura](docs/en/architecture.md) · [Documentación para desarrolladores](docs/en/README.md) · [Licencias de terceros](src-tauri/licenses/)

</details>

<a id="community"></a>

## Proyecto y comunidad

SAG Wiki se distribuye bajo la [licencia MIT](LICENSE). Dale una estrella en [GitHub](https://github.com/Zleap-AI/SAG-Wiki) o únete a la comunidad para compartir cómo organizas tus conocimientos.

[Informar de un problema](https://github.com/Zleap-AI/SAG-Wiki/issues) · [Contribuir](https://github.com/Zleap-AI/SAG-Wiki/pulls) · [Licencias de terceros](src-tauri/licenses/)

<table align="center">
  <tr><th>Discord</th><th>WeChat</th></tr>
  <tr>
    <td align="center"><img src="docs/assets/readme/discord-community-qr.jpg" alt="Código QR del servidor de Discord de SAG" width="196" /></td>
    <td align="center"><img src="docs/assets/readme/wechat-community-qr.png" alt="Código QR del grupo de WeChat de SAG" width="196" /></td>
  </tr>
</table>
