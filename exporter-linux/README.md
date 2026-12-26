# Summoners War Exporter on Linux (Steam + Proton)

The [Summoners War Exporter](https://github.com/Xzandro/sw-exporter) has a *Steam Mode*, but it is only enabled on Windows. With the small patch in this folder it also works on Linux.

**Playing on a phone or in an emulator?** Then you do not need this guide. Use the normal Linux AppImage of the exporter and follow its built-in help.

Tested in October 2026 on CachyOS (KDE Plasma, Wayland) with Summoners War from Steam, Proton and the Europe server. Other distributions should work in a similar way but are untested. This is an unofficial change, so please do not report problems with it to the exporter's developer.

## Before you start

- You need `git`, `python3` and [Node.js](https://nodejs.org) 24 or newer with `npm`.
- Start Summoners War in Steam once and close it again, so that Proton creates its folder.
- Some steps change system settings. How to undo them is described [below](#undo-everything).

## 1. Get the exporter and apply the patch

```bash
git clone https://github.com/Xzandro/sw-exporter.git ~/sw-exporter
cd ~/sw-exporter
git checkout eb7f8c0
```

Download [`linux-steam-mode.patch`](linux-steam-mode.patch) and [`swex-cert-proton.py`](swex-cert-proton.py) to your `Downloads` folder, then:

```bash
git apply ~/Downloads/linux-steam-mode.patch
npm install --allow-git=root
npm run build
```

`eb7f8c0` is the version the patch was made for. Newer versions may work too.

## 2. Allow port 443

Steam Mode listens on port 443. Linux normally reserves ports below 1024 for the administrator. This allows all programs to use ports from 443 upwards:

```bash
echo 'net.ipv4.ip_unprivileged_port_start=443' | sudo tee /etc/sysctl.d/99-swex.conf
sudo sysctl --system
```

## 3. Start the exporter in Steam Mode

```bash
cd ~/sw-exporter
npm start
```

Select **Steam Mode** and start the proxy. You are asked for your password, because the exporter adds the game servers to `/etc/hosts`. The first start also creates the certificate.

## 4. Make the game trust the certificate

Close Summoners War completely, wait about 10 seconds, then run:

```bash
python3 ~/Downloads/swex-cert-proton.py
```

The script finds the game in your Steam libraries and adds the exporter's certificate to the game's Proton folder only. It creates a backup (`user.reg.swex-backup`) first.

## 5. Play

Leave the proxy running and start the game through Steam. After logging in, the exporter reports that your profile data was saved. Import this JSON file in the SW Run-Planer under *Options*.

Next time, only start the exporter in Steam Mode and then the game. Repeat step 4 if you generate a new certificate or if Proton's folder for the game was reset.

## Troubleshooting

- **The game says "network connection failed":** the game does not trust the certificate yet. Repeat step 4 with the game closed.
- **It still fails:** the tested setup also had the certificate in the system's certificate store. Only do this if step 4 is not enough, because then many programs on your computer trust this certificate:

  Arch, CachyOS:

  ```bash
  sudo cp "$HOME/.config/Summoners War Exporter/swcerts/certs/ca.pem" /etc/ca-certificates/trust-source/anchors/swex.crt
  sudo update-ca-trust
  ```

  Debian, Ubuntu:

  ```bash
  sudo cp "$HOME/.config/Summoners War Exporter/swcerts/certs/ca.pem" /usr/local/share/ca-certificates/swex.crt
  sudo update-ca-certificates
  ```

- **`unable to verify the first certificate` in the log:** the exporter is connecting to itself. Check that the patch was applied.
- **The proxy starts, but the game never reaches it:** port 443 may be blocked or already in use. Check step 2 and close other local web servers.
- **The game cannot connect while the exporter is closed:** if the exporter crashed, its entries may still be in `/etc/hosts`. Start it again and close it normally, or remove the lines containing `qpyou.cn`.

## Undo everything

Close the exporter normally first, so that it cleans up `/etc/hosts`. Then remove the port setting (it is back to normal after a restart):

```bash
sudo rm /etc/sysctl.d/99-swex.conf
```

Only if you added the certificate to the system, on Arch and CachyOS:

```bash
sudo rm /etc/ca-certificates/trust-source/anchors/swex.crt
sudo update-ca-trust
```

On Debian and Ubuntu:

```bash
sudo rm /usr/local/share/ca-certificates/swex.crt
sudo update-ca-certificates --fresh
```

To remove the certificate from the game, delete the folder `steamapps/compatdata/2426960` in your Steam library while the game is closed. Proton creates it again at the next start. This also resets the game's local settings.

## What the patch changes

- Enables Steam Mode on Linux.
- Asks public DNS servers (1.1.1.1 and 8.8.8.8) for the game servers. Otherwise the exporter would find its own entries in `/etc/hosts` and connect to itself.
- Runs the Windows-only command `ipconfig` only on Windows.

The exporter and this patch are licensed under Apache-2.0. The certificate script belongs to the SW Run-Planer, see [LICENSE.md](../LICENSE.md).
