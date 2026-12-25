<p align="center">
  <img src="../../site/assets/mark.svg" width="96" alt="Binbo">
</p>

<h1 align="center">Binbo</h1>

<p align="center">Todos os seus drives na nuvem em um só aplicativo para Windows.</p>

<p align="center">
  <a href="https://binbo-drive.vercel.app">Site</a> |
  <a href="https://binbo-drive.vercel.app/download">Baixar</a> |
  <a href="https://binbo-drive.vercel.app/docs">Guia</a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-1.6.0-2f6fdb" alt="">
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-14213d" alt="">
  <img src="https://img.shields.io/badge/license-MIT-2f6fdb" alt="">
</p>

<p align="center">
  <a href="../../README.md">English</a> |
  <a href="README.ur.md">اردو</a> |
  <a href="README.hi.md">हिन्दी</a> |
  <a href="README.es.md">Español</a> |
  <a href="README.zh-CN.md">简体中文</a> |
  <a href="README.ar.md">العربية</a> |
  <a href="README.fr.md">Français</a> |
  <b>Português</b>
</p>

Binbo mostra lado a lado suas contas do Google Drive, MEGA, Koofr e Backblaze B2, sem precisar entrar e sair de cada uma.

## O que faz

- Navegue, visualize, envie e mova arquivos. Vários drives também podem aparecer como um só.
- Sincronize pastas do PC com um drive: só envio, só download ou nos dois sentidos.
- Antes da primeira sincronização você vê cada arquivo que vai mudar.
- Se uma sincronização fosse remover mais de 20%, o Binbo para e pergunta.

## Como funciona

<p align="center">
  <img src="../../docs/how-it-works.svg" alt="Binbo: Como funciona">
</p>

1. Você entra em cada serviço. Os acessos ficam criptografados no seu PC.
2. O [rclone](https://rclone.org/) transfere os arquivos, e o Binbo é a janela dele.
3. Arquivos removidos vão para a lixeira do drive ou do Windows.

## Instalação

[Baixe o instalador e abra](https://binbo-drive.vercel.app/download). O arquivo não é assinado, então o Windows SmartScreen pode avisar na primeira vez. Escolha **Mais informações** e depois **Executar assim mesmo**.

Para o Google Drive você cria seu próprio aplicativo do Google, de graça. É uma vez só e leva uns 10 minutos.

## Mais

- Esta é uma versão curta. O [README em inglês](../../README.md) traz todos os detalhes e como compilar.
- Relatos de erros e ideias são bem-vindos: [CONTRIBUTING](../../CONTRIBUTING.md)
- Licença: [MIT](../../LICENSE)
