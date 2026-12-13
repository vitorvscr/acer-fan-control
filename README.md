# Ventoinhas Acer Nitro

<img src="data/icons/96x96/apps/io.github.vitorvscr.AcerFanControl.png" alt="Ícone Acer Fan Control" width="96" height="96">

[![Build](https://github.com/vitorvscr/acer-fan-control/actions/workflows/build.yml/badge.svg)](https://github.com/vitorvscr/acer-fan-control/actions/workflows/build.yml)
[![Versão](https://img.shields.io/github/v/release/vitorvscr/acer-fan-control)](https://github.com/vitorvscr/acer-fan-control/releases/latest)
[![Licença MIT](https://img.shields.io/badge/licen%C3%A7a-MIT-blue)](LICENSE)

**Compatibilidade** · Acer Nitro AN515-44 com Ubuntu 24.04 ou mais recente, amd64. Testado em um AN515-44 com Ubuntu 26.04.

Painel GTK para acompanhar temperatura, uso e rotação das ventoinhas da CPU e da GPU dedicada no Acer Nitro AN515-44 com Ubuntu. A animação de cada ventoinha acompanha a rotação informada pelo firmware. O uso da GPU NVIDIA depende do driver e pode ficar indisponível quando a GPU está em repouso.

**Automático** entrega o controle ao firmware. **Máximo** ativa a rotação máxima até você mudar de modo ou o serviço ser interrompido, mesmo se fechar a janela. **Mínimo** usa 65% na CPU e 35% na GPU e restaura o automático se a CPU atingir 70 °C, a GPU atingir 65 °C ou uma leitura de temperatura ficar indisponível. **CoolBoost** ativa ou desativa o recurso do firmware.
As barras de CPU e GPU aplicam os ajustes em passos de 1% conforme você as move. Marque o controle automático de uma ventoinha para devolver somente ela ao firmware. Cada animação acelera e desacelera conforme a rotação medida.

## Instalação

Baixe o arquivo `.deb` em [Releases](https://github.com/vitorvscr/acer-fan-control/releases/latest). No diretório do download, instale com:

```sh
sudo apt install ./acer-fan-control_0.3.7_amd64.deb
```

Para verificar o download, baixe o `SHA256SUMS` da mesma versão e execute `sha256sum -c SHA256SUMS` no mesmo diretório.

Abra **Ventoinhas Acer Nitro** pelo menu de aplicativos. Os controles de ventoinha e CoolBoost funcionam sem senha na sessão local ativa. A instalação e a configuração do módulo exigem autenticação administrativa.

## Atualizações via APT

Adicione o repositório assinado uma vez. Em seguida, o APT pode instalar o aplicativo ou atualizar uma instalação anterior do `.deb`.

```sh
repo=https://vitorvscr.github.io/acer-fan-control
wget "$repo/acer-fan-control-archive.asc"
wget "$repo/acer-fan-control.sources"
gpg --show-keys --with-fingerprint acer-fan-control-archive.asc
```

Confira a impressão digital da chave antes de adicioná-la: `78CECA3886748D289AAADD4EC85AFA9A8C3BD098`.

```sh
sudo install -d -m755 /etc/apt/keyrings
sudo install -m644 acer-fan-control-archive.asc /etc/apt/keyrings/
sudo install -m644 acer-fan-control.sources /etc/apt/sources.list.d/
sudo apt update
sudo apt install acer-fan-control
```

As próximas versões assinadas entram nas atualizações normais do Ubuntu. Para atualizar só este aplicativo, use `sudo apt install --only-upgrade acer-fan-control` depois de `sudo apt update`.

## GitHub Packages

A mesma versão está no [GitHub Container Registry](https://github.com/users/vitorvscr/packages/container/package/acer-fan-control) como artefato OCI. Para baixar por linha de comando com o [ORAS](https://oras.land/):

```sh
oras pull ghcr.io/vitorvscr/acer-fan-control:v0.3.7
sha256sum -c SHA256SUMS
```

## Secure Boot

O pacote usa o módulo `acpi_call`, compilado pelo DKMS do Ubuntu. Se o instalador solicitar uma senha temporária para cadastrar a chave MOK, guarde-a para a reinicialização. Na primeira abertura, o aplicativo avisa quando falta a chave ou seu cadastro. Se a chave for removida mais tarde, abra **Configurações** e escolha **Configurar Secure Boot**. O terminal mostra a impressão digital e pede a reinicialização quando o cadastro fica pendente.

Na tela azul, escolha **Enroll MOK**, confira a impressão digital em **View Key**, selecione **Continue → Yes**, digite a senha temporária e selecione **Reboot**. Mantenha o Secure Boot ativo. Depois de voltar ao Ubuntu, abra o app e use a mesma opção para verificar o módulo.

## Compilação

Com Rust, Cargo e o pacote `libgtk-4-dev` instalados, execute `./build.sh` para gerar o pacote em `dist/`. O GitHub Actions executa os testes com `cargo test --locked` e guarda o `.deb` e seu checksum como artefatos da execução. Tags `vMAJOR.MINOR.PATCH` publicam a versão correspondente em Releases e Packages.

### Publicação de versões

Atualize a versão em `debian/control`, `Cargo.toml` e `Cargo.lock` e envie o commit para `main`. O GitHub Actions testa e compila o pacote, publica o `.deb` e o checksum em Releases, envia o mesmo pacote ao GHCR e atualiza o APT assinado pelo GitHub Pages. Tags de versão também acionam a esteira.

O repositório usa o segredo `APT_SIGNING_KEY` para assinar o APT. Para repetir a publicação de uma versão após uma falha, execute **Build Debian package** com a opção de publicação habilitada. O APT reutiliza o `.deb` da Release existente.


## Licença

MIT. O acesso WMI e os comandos das ventoinhas usam código do [NitroSense Linux](https://github.com/napejoon/nitrosense-linux/tree/098201b0ef81d1559c4529241e57f71e7c6410ee), de Tatsuya (napejoon). O pacote usa o firmware do próprio notebook para as operações.

O controle personalizado permite escolher a rotação ou delegar ao firmware para cada ventoinha. Os gráficos mostram até dois minutos de temperatura e uso. O painel exibe as frequências quando o driver as fornece. Os perfis de energia disponíveis vêm do serviço de perfis do Linux, e o atalho Áudio abre as configurações do GNOME.

## Consumo em repouso

O painel usa GTK4 e Rust. Com a janela fechada ou minimizada ele interrompe as consultas e a animação. Quando visível, o painel lê os sensores a cada dois segundos e usa a animação a até 60 quadros por segundo quando a janela está em primeiro plano. A animação também pode ser desligada no painel. O uso e a frequência da GPU são consultados a cada dez segundos, apenas com a GPU já ativa. No modo Automático o serviço termina após alguns segundos sem pedidos e o systemd mantém só o socket. O serviço permanece ativo quando precisa cronometrar o modo Máximo ou proteger a temperatura nos modos manuais.
