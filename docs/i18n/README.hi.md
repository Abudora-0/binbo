<p align="center">
  <img src="../../site/assets/mark.svg" width="96" alt="Binbo">
</p>

<h1 align="center">Binbo</h1>

<p align="center">आपकी हर क्लाउड ड्राइव, एक Windows ऐप में।</p>

<p align="center">
  <a href="https://binbo-drive.vercel.app">वेबसाइट</a> |
  <a href="https://binbo-drive.vercel.app/download">डाउनलोड</a> |
  <a href="https://binbo-drive.vercel.app/docs">गाइड</a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-1.6.0-2f6fdb" alt="">
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-14213d" alt="">
  <img src="https://img.shields.io/badge/license-MIT-2f6fdb" alt="">
</p>

<p align="center">
  <a href="../../README.md">English</a> |
  <a href="README.ur.md">اردو</a> |
  <b>हिन्दी</b> |
  <a href="README.es.md">Español</a> |
  <a href="README.zh-CN.md">简体中文</a> |
  <a href="README.ar.md">العربية</a> |
  <a href="README.fr.md">Français</a> |
  <a href="README.pt-BR.md">Português</a>
</p>

Binbo आपके Google Drive, MEGA, Koofr और Backblaze B2 खाते साथ-साथ दिखाता है, ताकि बार-बार साइन इन और आउट न करना पड़े।

## यह क्या करता है

- फ़ाइलें देखें, प्रीव्यू करें, अपलोड करें और दूसरी जगह ले जाएँ। कई ड्राइव को एक बनाकर भी देख सकते हैं।
- पीसी के फ़ोल्डर को ड्राइव के फ़ोल्डर से सिंक रखें: ऊपर, नीचे या दोनों तरफ़।
- पहले सिंक से पहले आप हर वह फ़ाइल देखते हैं जो बदलेगी।
- अगर सिंक 20% से ज़्यादा फ़ाइलें हटाने वाला हो, तो Binbo रुककर पूछता है।

## यह कैसे काम करता है

<p align="center">
  <img src="../../docs/how-it-works.svg" alt="Binbo: यह कैसे काम करता है">
</p>

1. आप हर सेवा में साइन इन करते हैं। साइन-इन आपके पीसी पर एन्क्रिप्ट होकर रहते हैं।
2. फ़ाइलें [rclone](https://rclone.org/) भेजता है, और Binbo उसकी विंडो है।
3. हटाई गई फ़ाइलें ड्राइव के ट्रैश या Recycle Bin में जाती हैं।

## इंस्टॉल करना

[इंस्टॉलर डाउनलोड करें और चलाएँ](https://binbo-drive.vercel.app/download)। फ़ाइल पर डिजिटल हस्ताक्षर नहीं हैं, इसलिए पहली बार Windows SmartScreen चेतावनी दे सकता है। **More info** और फिर **Run anyway** चुनें।

Google Drive के लिए आप अपना मुफ़्त Google ऐप बनाते हैं। यह एक बार का, करीब 10 मिनट का काम है।

## और जानकारी

- यह छोटा अनुवाद है। पूरी जानकारी और सोर्स से बनाने का तरीका [अंग्रेज़ी README](../../README.md) में है।
- बग रिपोर्ट और सुझावों का स्वागत है: [CONTRIBUTING](../../CONTRIBUTING.md)
- लाइसेंस: [MIT](../../LICENSE)
