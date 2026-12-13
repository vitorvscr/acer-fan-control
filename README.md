# Ventoinhas Acer Nitro

Painel GTK para acompanhar temperatura, uso e rotação das ventoinhas da CPU e da GPU dedicada no Acer Nitro AN515-44 com Ubuntu. A animação de cada ventoinha acompanha a rotação informada pelo firmware. O uso da GPU NVIDIA depende do driver e pode ficar indisponível quando a GPU está em repouso.

**Automático** entrega o controle ao firmware. **Máximo** ativa a rotação máxima por 60 segundos. **Mínimo** usa 35% e restaura o automático se a CPU atingir 70 °C, a GPU atingir 65 °C ou uma leitura de temperatura ficar indisponível. **CoolBoost** ativa ou desativa o recurso do firmware.

## Instalação

Em **Actions**, abra uma execução bem-sucedida de **Build Debian package** e baixe o artefato **acer-fan-control-deb**. Extraia o ZIP e instale o pacote pelo terminal, dentro da pasta extraída.

```sh
sudo apt install ./acer-fan-control_0.3.0_amd64.deb
```

Abra **Ventoinhas Acer Nitro** pelo menu de aplicativos. Os controles de ventoinha e CoolBoost funcionam sem senha na sessão local ativa. A instalação e a configuração do módulo exigem autenticação administrativa.

## Secure Boot

O pacote usa o módulo `acpi_call`, compilado pelo DKMS do Ubuntu. Se o instalador solicitar uma senha temporária para cadastrar a chave MOK, guarde-a para a reinicialização. Na primeira abertura, o aplicativo avisa quando falta a chave ou seu cadastro. Se a chave for removida mais tarde, abra **Configurações** e escolha **Configurar Secure Boot**. O terminal mostra a impressão digital e pede a reinicialização quando o cadastro fica pendente.

Na tela azul, escolha **Enroll MOK**, confira a impressão digital em **View Key**, selecione **Continue → Yes**, digite a senha temporária e selecione **Reboot**. Mantenha o Secure Boot ativo. Depois de voltar ao Ubuntu, abra o app e use a mesma opção para verificar o módulo.

## Compilação

Com Rust, Cargo e o pacote `libgtk-4-dev` instalados, execute `./build.sh` para gerar o pacote em `dist/`. O GitHub Actions executa o mesmo script e guarda o `.deb` como artefato da execução.

## Licença

MIT. O acesso WMI e os comandos das ventoinhas usam código do [NitroSense Linux](https://github.com/napejoon/nitrosense-linux/tree/098201b0ef81d1559c4529241e57f71e7c6410ee), de Tatsuya (napejoon). O pacote usa o firmware do próprio notebook para as operações.

O controle personalizado permite escolher a rotação ou delegar ao firmware para cada ventoinha. Os gráficos mostram até dois minutos de temperatura e uso. O painel exibe as frequências quando o driver as fornece. Os perfis de energia disponíveis vêm do serviço de perfis do Linux, e o atalho Áudio abre as configurações do GNOME.

## Consumo em repouso

O painel usa GTK4 e Rust. Com a janela fechada ou minimizada ele interrompe as consultas e a animação. Quando visível, o painel lê os sensores a cada dois segundos e limita a animação a seis quadros por segundo. A animação também pode ser desligada no painel. O uso e a frequência da GPU são consultados a cada dez segundos, apenas com a GPU já ativa. No modo Automático o serviço termina após alguns segundos sem pedidos e o systemd mantém só o socket. O serviço permanece ativo quando precisa cronometrar o modo Máximo ou proteger a temperatura nos modos manuais.
