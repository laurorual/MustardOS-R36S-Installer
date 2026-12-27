# MustardOS R36S Installer

<p align="center"><img src="docs/app.pt-BR.png" width="440" alt="O app no Linux, pronto para atualizar um cartão"></p>

[English](README.md)

Põe o [MustardOS para R36S/R35S](https://github.com/laurorual/MustardOS-R36S-port)
em um cartão microSD e atualiza um cartão que já tem o sistema. Coloque o
cartão, aperte o botão, espere.

> **Port não oficial. Não é feito, aprovado nem suportado pela equipe do
> MustardOS.** Peça ajuda somente nas issues deste repositório.

## Baixar

Na [última versão](https://github.com/laurorual/MustardOS-R36S-Installer/releases/latest):

| Seu aparelho | Arquivo | Como abrir |
|---|---|---|
| PC com Linux | [x86_64.AppImage](https://github.com/laurorual/MustardOS-R36S-Installer/releases/latest/download/MustardOS-R36S-Installer-x86_64.AppImage) | Permita a execução (propriedades do arquivo → Executável) e abra. Ele pede a sua senha na hora de gravar. |
| PC com Windows 10 ou 11 (experimental) | [windows-setup.exe](https://github.com/laurorual/MustardOS-R36S-Installer/releases/latest/download/MustardOS-R36S-Installer-windows-setup.exe) | Se aparecer "O Windows protegeu o computador": Mais informações → Executar assim mesmo. Ele pede o administrador. |
| Celular Android (8 ou mais novo) | [android.apk](https://github.com/laurorual/MustardOS-R36S-Installer/releases/latest/download/MustardOS-R36S-Installer-android.apk) | Permita instalar desta fonte. É preciso um leitor de cartão USB: o slot do próprio celular não funciona. |

O app procura versões novas dele mesmo quando abre e oferece a atualização. A
seta redonda no topo procura de novo.

## Instalar

1. Guarde o cartão original do console como está e use outro, de 8 GB ou mais.
   **Tudo o que estiver nele será apagado.**
2. Coloque o cartão no leitor e aperte **Instalar**.
3. Escolha o seu console. Não sabe? Comece por "R35S ou R36S original".
4. Espere o "Pronto!", coloque o cartão no slot 1 e ligue o console.

A tela ficou preta? Coloque o cartão de volta no leitor, escolha **Trocar o
modelo do console** e tente outro. Não é preciso instalar de novo.

## Atualizar

Coloque o cartão do console no leitor e aperte **Atualizar**. Jogos, saves e
configurações ficam. Antes, a versão atual é guardada no PC ou celular; para
tê-la de volta, coloque o cartão outra vez e escolha **Voltar**.

Sem internet, ou quer outra versão? "Usar um arquivo que já baixei" aceita o
arquivo `.img.xz` de qualquer versão.

## Não deu certo?

O app grava um log da última operação: `MustardOS-R36S-Installer-log.txt`, na
pasta Downloads (no Android 8 e 9, a tela de erro diz onde ele está). Anexe
esse arquivo ao [abrir uma issue](https://github.com/laurorual/MustardOS-R36S-Installer/issues).
Ele tem as versões do app, do sistema e da imagem, o cartão, cada etapa e o
erro; não tem nomes de pastas, de volumes nem números de série. A operação
seguinte começa o arquivo de novo.

## Mais

[Como funciona e como compilar](docs/BUILDING.md) (em inglês) · Licença:
[GPL-2.0-or-later](LICENSE)
