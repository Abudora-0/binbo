<p align="center">
  <img src="../../site/assets/mark.svg" width="96" alt="Binbo">
</p>

<h1 align="center">Binbo</h1>

<p align="center">Todas tus nubes en una sola aplicación de Windows.</p>

<p align="center">
  <a href="https://binbo-drive.vercel.app">Sitio web</a> |
  <a href="https://binbo-drive.vercel.app/download">Descargar</a> |
  <a href="https://binbo-drive.vercel.app/docs">Guía</a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-1.7.0-2f6fdb" alt="">
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-14213d" alt="">
  <img src="https://img.shields.io/badge/license-MIT-2f6fdb" alt="">
</p>

<p align="center">
  <a href="../../README.md">English</a> |
  <a href="README.ur.md">اردو</a> |
  <a href="README.hi.md">हिन्दी</a> |
  <b>Español</b> |
  <a href="README.zh-CN.md">简体中文</a> |
  <a href="README.ar.md">العربية</a> |
  <a href="README.fr.md">Français</a> |
  <a href="README.pt-BR.md">Português</a>
</p>

Binbo muestra juntas tus cuentas de Google Drive, MEGA, Koofr y Backblaze B2, para que no tengas que entrar y salir de cada una.

## Qué hace

- Explora, previsualiza, sube y mueve archivos. También puede mostrar varias unidades como una sola.
- Sincroniza carpetas de tu PC con una unidad: de subida, de bajada o en ambos sentidos.
- Antes de la primera sincronización ves cada archivo que va a cambiar.
- Si una sincronización fuera a eliminar más del 20 %, Binbo se detiene y pregunta.

## Cómo funciona

<p align="center">
  <img src="../../docs/how-it-works.svg" alt="Binbo: Cómo funciona">
</p>

1. Inicias sesión en cada servicio. Los accesos quedan cifrados en tu PC.
2. [rclone](https://rclone.org/) transfiere los archivos y Binbo es su ventana.
3. Los archivos eliminados van a la papelera de la unidad o a la de Windows.

## Instalación

[Descarga el instalador y ábrelo](https://binbo-drive.vercel.app/download). El archivo no está firmado, así que Windows SmartScreen puede avisarte la primera vez. Elige **Más información** y luego **Ejecutar de todas formas**.

Para Google Drive creas tu propia aplicación de Google, gratis. Se hace una vez y lleva unos 10 minutos.

## Más

- Esta es una versión corta. El [README en inglés](../../README.md) tiene todos los detalles y cómo compilarlo.
- Los avisos de errores y las ideas son bienvenidos: [CONTRIBUTING](../../CONTRIBUTING.md)
- Licencia: [MIT](../../LICENSE)
