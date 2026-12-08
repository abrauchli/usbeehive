# usbeehive cable report

usbeehive <VERSION>

## USB-C port 0

Names (device-supplied, escaped):

```text
Headline: USB-C Port 0
Subtitle: Device connected
Cable vendor: Apple, Inc.
```

| Fact | Value | Source |
|---|---|---|
| Partner connected | yes |  |
| Cable present | yes |  |
| Cable speed | USB 3.2 Gen 2 (10 Gbps) | emarker claim |
| Cable max current | 5A | emarker claim |
| Cable max power | 240W | emarker claim |
| Cable max VBUS | 50V | emarker claim |
| Cable EPR capable | yes | emarker claim |
| Cable type | passive | emarker claim |
| Cable latency | up to 10 ns | emarker claim |
| Cable VID | 0x05AC | emarker claim |
| Cable PID | 0x0000 | emarker claim |
| Charger maximum | 140W | charger claim |

Raw identity VDOs:

| Identity | Index | Role | Value |
|---|---|---|---|
| cable (SOP') | 0 | ID Header | 0x180005AC |
| cable (SOP') | 1 | Cert Stat | 0x00000000 |
| cable (SOP') | 2 | Product | 0x00000000 |
| cable (SOP') | 3 | Cable VDO | 0x00022642 |

Cable trust: clean, no flags

Charger profiles:

- 5.0V at 3.00A = 15W
- 9.0V at 3.00A = 27W
- 15.0V at 3.00A = 45W
- 20.0V at 5.00A = 100W
- 28.0V at 5.00A = 140W

Verdicts:

- charging (info): Charging at up to 140W
- cable_trust (info): The cable's e-marker was read and nothing is flagged

Open this link to file the report (nothing is sent automatically): https://github.com/abrauchli/usbeehive/issues/new?template=cable-report.yml&title=%5BCable%20report%5D%20VID%200x05AC%2C%20USB%203.2%20Gen%202%20%2810%20Gbps%29&report=%23%20usbeehive%20cable%20report%0A%0Ausbeehive%20<VERSION>%0A%0A%23%23%20USB-C%20port%200%0A%0ANames%20%28device-supplied%2C%20escaped%29%3A%0A%0A%60%60%60text%0AHeadline%3A%20USB-C%20Port%200%0ASubtitle%3A%20Device%20connected%0ACable%20vendor%3A%20Apple%2C%20Inc.%0A%60%60%60%0A%0A%7C%20Fact%20%7C%20Value%20%7C%20Source%20%7C%0A%7C---%7C---%7C---%7C%0A%7C%20Partner%20connected%20%7C%20yes%20%7C%20%20%7C%0A%7C%20Cable%20present%20%7C%20yes%20%7C%20%20%7C%0A%7C%20Cable%20speed%20%7C%20USB%203.2%20Gen%202%20%2810%20Gbps%29%20%7C%20emarker%20claim%20%7C%0A%7C%20Cable%20max%20current%20%7C%205A%20%7C%20emarker%20claim%20%7C%0A%7C%20Cable%20max%20power%20%7C%20240W%20%7C%20emarker%20claim%20%7C%0A%7C%20Cable%20max%20VBUS%20%7C%2050V%20%7C%20emarker%20claim%20%7C%0A%7C%20Cable%20EPR%20capable%20%7C%20yes%20%7C%20emarker%20claim%20%7C%0A%7C%20Cable%20type%20%7C%20passive%20%7C%20emarker%20claim%20%7C%0A%7C%20Cable%20latency%20%7C%20up%20to%2010%20ns%20%7C%20emarker%20claim%20%7C%0A%7C%20Cable%20VID%20%7C%200x05AC%20%7C%20emarker%20claim%20%7C%0A%7C%20Cable%20PID%20%7C%200x0000%20%7C%20emarker%20claim%20%7C%0A%7C%20Charger%20maximum%20%7C%20140W%20%7C%20charger%20claim%20%7C%0A%0ARaw%20identity%20VDOs%3A%0A%0A%7C%20Identity%20%7C%20Index%20%7C%20Role%20%7C%20Value%20%7C%0A%7C---%7C---%7C---%7C---%7C%0A%7C%20cable%20%28SOP%27%29%20%7C%200%20%7C%20ID%20Header%20%7C%200x180005AC%20%7C%0A%7C%20cable%20%28SOP%27%29%20%7C%201%20%7C%20Cert%20Stat%20%7C%200x00000000%20%7C%0A%7C%20cable%20%28SOP%27%29%20%7C%202%20%7C%20Product%20%7C%200x00000000%20%7C%0A%7C%20cable%20%28SOP%27%29%20%7C%203%20%7C%20Cable%20VDO%20%7C%200x00022642%20%7C%0A%0ACable%20trust%3A%20clean%2C%20no%20flags%0A%0ACharger%20profiles%3A%0A%0A-%205.0V%20at%203.00A%20%3D%2015W%0A-%209.0V%20at%203.00A%20%3D%2027W%0A-%2015.0V%20at%203.00A%20%3D%2045W%0A-%2020.0V%20at%205.00A%20%3D%20100W%0A-%2028.0V%20at%205.00A%20%3D%20140W%0A%0AVerdicts%3A%0A%0A-%20charging%20%28info%29%3A%20Charging%20at%20up%20to%20140W%0A-%20cable_trust%20%28info%29%3A%20The%20cable%27s%20e-marker%20was%20read%20and%20nothing%20is%20flagged%0A
