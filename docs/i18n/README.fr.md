<p align="center">
  <img src="../../site/assets/mark.svg" width="96" alt="Binbo">
</p>

<h1 align="center">Binbo</h1>

<p align="center">Tous vos espaces cloud dans une seule application Windows.</p>

<p align="center">
  <a href="https://binbo-drive.vercel.app">Site web</a> |
  <a href="https://binbo-drive.vercel.app/download">Télécharger</a> |
  <a href="https://binbo-drive.vercel.app/docs">Guide</a>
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
  <a href="README.es.md">Español</a> |
  <a href="README.zh-CN.md">简体中文</a> |
  <a href="README.ar.md">العربية</a> |
  <b>Français</b> |
  <a href="README.pt-BR.md">Português</a>
</p>

Binbo affiche côte à côte vos comptes Google Drive, MEGA, Koofr et Backblaze B2, pour ne plus se connecter et se déconnecter sans cesse.

## Ce que ça fait

- Parcourez, prévisualisez, envoyez et déplacez des fichiers. Plusieurs espaces peuvent aussi n'en faire qu'un.
- Synchronisez des dossiers du PC avec un espace : envoi, réception ou les deux sens.
- Avant la première synchronisation, vous voyez chaque fichier qui va changer.
- Si une synchronisation devait supprimer plus de 20 % des fichiers, Binbo s'arrête et demande.

## Comment ça marche

<p align="center">
  <img src="../../docs/how-it-works.svg" alt="Binbo: Comment ça marche">
</p>

1. Vous vous connectez à chaque service. Les accès restent chiffrés sur votre PC.
2. [rclone](https://rclone.org/) transfère les fichiers et Binbo en est la fenêtre.
3. Les fichiers supprimés vont dans la corbeille de l'espace ou celle de Windows.

## Installation

[Téléchargez l'installateur et ouvrez-le](https://binbo-drive.vercel.app/download). Le fichier n'est pas signé, donc Windows SmartScreen peut vous avertir la première fois. Choisissez **Informations complémentaires**, puis **Exécuter quand même**.

Pour Google Drive, vous créez votre propre application Google, gratuitement. C'est à faire une fois, en 10 minutes environ.

## En savoir plus

- Ceci est une version courte. Le [README en anglais](../../README.md) contient tous les détails et la compilation.
- Les signalements de bugs et les idées sont bienvenus : [CONTRIBUTING](../../CONTRIBUTING.md)
- Licence : [MIT](../../LICENSE)
