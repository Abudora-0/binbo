<div dir="rtl">

<p align="center">
  <img src="../../site/assets/mark.svg" width="96" alt="Binbo">
</p>

<h1 align="center">Binbo</h1>

<p align="center">كل مساحاتك السحابية في تطبيق Windows واحد.</p>

<p align="center">
  <a href="https://binbo-drive.vercel.app">الموقع</a> |
  <a href="https://binbo-drive.vercel.app/download">تنزيل</a> |
  <a href="https://binbo-drive.vercel.app/docs">الدليل</a>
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
  <b>العربية</b> |
  <a href="README.fr.md">Français</a> |
  <a href="README.pt-BR.md">Português</a>
</p>

يعرض Binbo حسابات Google Drive وMEGA وKoofr وBackblaze B2 جنبًا إلى جنب، فلا تحتاج إلى تسجيل الدخول والخروج كل مرة.

## ماذا يفعل

- تصفّح الملفات وعاينها وارفعها وانقلها. ويمكن عرض عدة مساحات كأنها واحدة.
- زامن مجلدات جهازك مع مساحة سحابية: رفعًا أو تنزيلًا أو في الاتجاهين.
- قبل أول مزامنة ترى كل ملف سيتغير.
- إذا كانت المزامنة ستحذف أكثر من 20% من الملفات، يتوقف Binbo ويسألك.

## كيف يعمل

<p align="center">
  <img src="../../docs/how-it-works.svg" alt="Binbo: كيف يعمل">
</p>

1. تسجّل الدخول إلى كل خدمة، وتبقى بيانات الدخول مشفرة على جهازك.
2. ينقل [rclone](https://rclone.org/) الملفات، وBinbo هو نافذته.
3. الملفات المحذوفة تذهب إلى مهملات المساحة السحابية أو سلة محذوفات Windows.

## التثبيت

‏[نزّل ملف التثبيت وشغّله](https://binbo-drive.vercel.app/download). الملف غير موقّع رقميًا، لذلك قد يحذّرك Windows SmartScreen في المرة الأولى. اختر **مزيد من المعلومات** ثم **التشغيل على أي حال**.

من أجل Google Drive تنشئ تطبيق Google خاصًا بك مجانًا. يتم ذلك مرة واحدة ويستغرق نحو 10 دقائق.

## المزيد

- هذه نسخة مختصرة. تجد كل التفاصيل وطريقة البناء من المصدر في [README بالإنجليزية](../../README.md).
- نرحب ببلاغات الأخطاء والأفكار: [CONTRIBUTING](../../CONTRIBUTING.md)
- الرخصة: [MIT](../../LICENSE)

</div>
