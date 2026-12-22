# Privacy

Riina has no accounts, analytics or telemetry. It does not send crash reports.
Settings, playback history, logs and crash files stay in your profile. On
Windows that is `%LOCALAPPDATA%\riina`.

Riina connects to another computer only for something you ask for or allow:

| When | Where | What the other side can see |
|---|---|---|
| You allow update checks, check by hand or download an update | GitHub | Your IP address and Riina's version |
| You search for or download subtitles, or turn on automatic search | The subtitle service you chose: OpenSubtitles, Assrt or Shooter | Your IP address, the title, name or fingerprint of the file, and your account if you signed in |
| You browse, install or update plugins | GitHub | Your IP address and the plugin you requested |
| You open a stream or web address | That server | What any media player or browser reveals to it |
| You enable a plugin with network access | The hosts listed when you approve the plugin | Whatever that plugin sends |

Riina asks about update checks after its first launch, and General settings can
change the answer. Automatic subtitle search is off by default. Each service
follows its own privacy policy, for example
[GitHub](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement)
and [OpenSubtitles](https://www.opensubtitles.com/).
