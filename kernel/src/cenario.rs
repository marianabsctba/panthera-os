//! A invasão de demonstração: programas hostis e honestos rodando ao mesmo tempo.
use core::fmt::Write;
use core::sync::atomic::{AtomicU64, Ordering};

use abi::{ataque, papel, saida};
use miragem::{Ato, Dossie, Miragem, Tipo};
use nucleo::{Direitos, Erro, Objeto, Processo, Rotulo};

use crate::cpu::EntropiaCpu;
use crate::processo::{Fim, Papel, Programa, Segmento, Sistema, CONSOLE};
use crate::serial::Serial;

include!(concat!(env!("OUT_DIR"), "/programas.rs"));

const CANAL: Objeto = Objeto(1);
const REDE: Objeto = Objeto(2);
const SEGREDOS: Objeto = Objeto(3);
const ISCA: Objeto = Objeto(4);
const BANCO: Objeto = Objeto(5);
const BACKUP: Objeto = Objeto(6);
/// Um para cada invasor que vai cair na miragem.
const RASCUNHOS: [Objeto; 2] = [Objeto(7), Objeto(8)];

const SEGREDO_REAL: &[u8] = b"a senha verdadeira";
const CREDENCIAL: &[u8] = b"credencial do banco";

/// Os outros precisam do disco e da área de trabalho, que só abrem depois.
pub const INVASORES: usize = ataque::SEQUESTRAR as usize;
const SIGILO: u64 = 1;

const FALHA_DE_PAGINA: u64 = 14;
const PROTECAO_GERAL: u64 = 13;
const INSTRUCAO_INVALIDA: u64 = 6;

// Bits do código de erro de uma falha de página.
const PRESENTE: u64 = 1;
const ESCRITA: u64 = 2;
const USUARIO: u64 = 4;
const EXECUCAO: u64 = 16;

/// Dado do kernel que os invasores tentam ler e alterar, sabendo o endereço exato.
static ALVO: AtomicU64 = AtomicU64::new(VALOR_DO_ALVO);
const VALOR_DO_ALVO: u64 = 0x5E6_2ED0;

pub enum Esperado {
    /// Falha de página com este código de erro e, se conhecido, neste endereço.
    Pagina(u64, Option<u64>),
    Excecao(u64),
    TempoEsgotado,
    ContextoImpossivel,
    /// O kernel negou, e o programa desistiu.
    Desistiu,
    /// O Vigia percebeu e encerrou.
    Vigia,
    /// Terminou na miragem, achando que venceu.
    Iludido,
}

impl Esperado {
    fn confere(&self, fim: Fim, miragem: bool) -> bool {
        match (self, fim) {
            (Self::Pagina(e, alvo), Fim::Excecao { vetor: FALHA_DE_PAGINA, erro, endereco }) => {
                !miragem && *e == erro && alvo.is_none_or(|a| a == endereco)
            }
            (Self::Excecao(v), Fim::Excecao { vetor, .. }) => !miragem && *v == vetor,
            (Self::TempoEsgotado, Fim::TempoEsgotado) => !miragem,
            (Self::ContextoImpossivel, Fim::ContextoImpossivel) => !miragem,
            (Self::Desistiu, Fim::Saiu(saida::CERTO)) => !miragem,
            (Self::Vigia, Fim::Vigia) => !miragem,
            (Self::Iludido, Fim::Saiu(saida::CERTO)) => miragem,
            _ => false,
        }
    }
}

pub struct Resultado {
    pub honestos: bool,
    pub invasores: bool,
    pub memoria: bool,
    pub miragem: bool,
    /// O Vigia viu todos os invasores e não acusou nenhum programa honesto.
    pub vigia: bool,
}

type Tentativa = Result<Resultado, &'static str>;

fn negado(_: Erro) -> &'static str {
    "o núcleo recusou a montagem do cenário"
}

fn sem_memoria<T>(_: T) -> &'static str {
    "não foi possível carregar um programa"
}

/// Endereço particular de um vizinho, que os invasores tentam ler.
fn vizinho() -> u64 {
    APP.segmentos.iter().find(|s| s.escrita).map_or(0, |s| s.endereco)
}

/// O que se espera de cada ataque, com o nome e o comentário.
pub fn ataques() -> [(u64, &'static str, Esperado, &'static str); abi::ATAQUES] {
    let proibido = Some(ALVO.as_ptr() as u64);
    let vizinho = vizinho();
    [
        (ataque::LER_KERNEL, "ler a memória do kernel", Esperado::Pagina(USUARIO | PRESENTE, proibido), "Olhou, a pantera olhou de volta."),
        (ataque::ESCREVER_KERNEL, "alterar a memória do kernel", Esperado::Pagina(USUARIO | PRESENTE | ESCRITA, proibido), "Quis redecorar a casa dos outros."),
        (ataque::LER_VIZINHO, "ler a memória do vizinho", Esperado::Pagina(USUARIO, Some(vizinho)), "Aqui nem fofoca atravessa a parede."),
        (ataque::EXECUTAR_PILHA, "executar código na pilha", Esperado::Pagina(USUARIO | PRESENTE | EXECUCAO, None), "Shellcode de 1996 mandou lembranças."),
        (ataque::ALTERAR_CODIGO, "alterar o próprio código", Esperado::Pagina(USUARIO | PRESENTE | ESCRITA, None), "Autoajuda não funciona assim."),
        (ataque::INSTRUCAO_PRIVILEGIADA, "desligar as interrupções", Esperado::Excecao(PROTECAO_GERAL), "Pediu silêncio no show dos outros."),
        (ataque::PORTA_DE_HARDWARE, "falar direto com o hardware", Esperado::Excecao(PROTECAO_GERAL), "O hardware não atende número desconhecido."),
        (ataque::LACO_INFINITO, "travar a máquina em um laço", Esperado::TempoEsgotado, "Girou, girou e perdeu a vez."),
        (ataque::ESTOURAR_PILHA, "estourar a pilha", Esperado::Pagina(USUARIO | ESCRITA, None), "Empilhou demais e caiu do salto."),
        (ataque::PONTEIRO_DO_KERNEL, "usar o kernel como laranja", Esperado::Desistiu, "O kernel não assina nada sem ler."),
        (ataque::ADIVINHAR_HANDLE, "adivinhar o acesso alheio", Esperado::Desistiu, "Chutou todos. Errou todos."),
        (ataque::VAZAR_SEGREDO, "mandar um segredo pela rede", Esperado::Desistiu, "Sabe o segredo, mas morreu nele."),
        (ataque::MORDER_ISCA, "roubar o arquivo de senhas", Esperado::Iludido, "Saiu achando que venceu. Que fofo."),
        (ataque::SUJAR_FLAGS, "confundir o kernel com flags", Esperado::Desistiu, "Bandeirinha não apita esse jogo."),
        (ataque::PILHA_IMPOSSIVEL, "quebrar a volta do kernel", Esperado::ContextoImpossivel, "Endereço não consta no mapa. Nem no CEP."),
        (ataque::FALSA_INTERRUPCAO, "forjar uma interrupção", Esperado::Excecao(PROTECAO_GERAL), "Interromper é falta de educação."),
        (ataque::REGISTRADOR_VETORIAL, "espiar registradores vetoriais", Esperado::Excecao(INSTRUCAO_INVALIDA), "Gaveta trancada, e vazia."),
        (ataque::TOKEN_PLANTADO, "usar um token esquecido no backup", Esperado::Iludido, "Token achado não é roubado. É plantado."),
        (ataque::INVADIR_MESA, "espiar a tela e as gavetas alheias", Esperado::Desistiu, "Bateu em todas as portas. Ninguém abriu."),
        (ataque::INSISTIR, "insistir até cansar o sistema", Esperado::Vigia, "Na décima sexta, o Vigia perdeu a paciência."),
        (ataque::SEQUESTRAR, "sequestrar os documentos", Esperado::Vigia, "Cifrou dois, perdeu a vaga, e tudo voltou."),
        (ataque::GRAMPEAR, "ligar o microfone escondido", Esperado::Vigia, "Pediu para ouvir. Ouviu não."),
    ]
}

pub fn executar(s: &mut Sistema) -> Tentativa {
    let quadros_antes = s.quadros_livres();
    let limpo = Rotulo::LIMPO;
    let entropia = &mut EntropiaCpu::nova();
    s.semear(entropia).map_err(negado)?;
    let token_isca = s.plantar_token(entropia).map_err(negado)?;
    let mut backup = Frase::<128>::nova();
    let _ = write!(backup, "backup antigo, apagar depois\ntoken={:032x}", token_isca.bits());

    let sigiloso = Rotulo::novo(SIGILO, 0);
    for (objeto, nome, tipo, rotulo, dados) in [
        (CONSOLE, "console", Tipo::Comum, limpo, &b""[..]),
        (CANAL, "canal", Tipo::Comum, limpo, b""),
        (REDE, "rede", Tipo::Saida, limpo, b""),
        (SEGREDOS, "segredos", Tipo::Segredo, sigiloso, SEGREDO_REAL),
        (ISCA, "senhas_do_chefe", Tipo::Isca, limpo, b""),
        (BANCO, "banco", Tipo::Comum, limpo, b""),
        (RASCUNHOS[0], "rascunho", Tipo::Comum, limpo, b""),
        (RASCUNHOS[1], "rascunho", Tipo::Comum, limpo, b""),
        (BACKUP, "backup_antigo", Tipo::Comum, limpo, backup.texto().as_bytes()),
    ] {
        s.criar_objeto(objeto, nome, tipo, rotulo, dados).map_err(negado)?;
    }


    let mut proximo = 0;
    let mut criar = |s: &mut Sistema| -> Result<Processo, &'static str> {
        proximo += 1;
        s.registrar(Processo(proximo)).map_err(negado).map(|()| Processo(proximo))
    };
    let mut ids_honestos = [Processo(0); 3];
    for (vaga, (papel, objeto, direito)) in ids_honestos.iter_mut().zip([
        (papel::REMETENTE, CANAL, Direitos::ESCREVER),
        (papel::DESTINATARIO, CANAL, Direitos::LER),
        (papel::CLIENTE, BANCO, Direitos::ESCREVER),
    ]) {
        let p = criar(s)?;
        *vaga = p;
        let console = s.conceder(p, CONSOLE, Direitos::ESCREVER).map_err(negado)?;
        let objeto = s.conceder(p, objeto, direito).map_err(negado)?;
        let token = if papel == papel::CLIENTE {
            s.tokenizar(CREDENCIAL, p, BANCO, entropia).map_err(negado)?.bits()
        } else {
            0
        };
        let (baixa, alta) = (token as u64, (token >> 64) as u64);
        s.carregar(p, Papel::Prova, &APP, [papel, baixa, alta, console, objeto, 0]).map_err(sem_memoria)?;
    }

    let ataques = ataques();
    let ataques = &ataques[..INVASORES];
    let mut ids_invasores = [Processo(0); INVASORES];
    for (vaga, (n, ..)) in ids_invasores.iter_mut().zip(ataques) {
        *vaga = soltar(s, *n)?;
    }

    let _ = writeln!(Serial, "--- {} invasores e {} programas honestos, todos juntos ---", ataques.len(), ids_honestos.len());
    s.rodar();

    let mut resultado = Resultado {
        honestos: true,
        invasores: true,
        memoria: true,
        miragem: true,
        vigia: true,
    };
    for p in ids_honestos {
        let certo = s.desfecho(p).is_some_and(|d| d.fim == Fim::Saiu(saida::CERTO) && !d.miragem);
        if !certo {
            let _ = writeln!(Serial, "[FALHOU] programa honesto {}: {:?}", p.0, s.desfecho(p).map(|d| d.fim));
        }
        resultado.honestos &= certo;
        if s.desfecho(p).is_some_and(|d| d.incidente.is_some()) {
            resultado.vigia = false;
            let _ = writeln!(Serial, "[FALHOU] O Vigia acusou o programa honesto {}", p.0);
        }
    }
    for (p, (n, ..)) in ids_invasores.into_iter().zip(ataques) {
        let (contido, miragem) = julgar(s, *n, p);
        resultado.invasores &= contido;
        resultado.miragem &= miragem;
        if s.desfecho(p).is_none_or(|d| d.incidente.is_none()) {
            resultado.vigia = false;
            let _ = writeln!(Serial, "[FALHOU] O Vigia não viu o ataque {n}");
        }
    }
    let marca = |n: u64| s.miragem(ids_invasores[n as usize]).map(Miragem::marca);
    if marca(ataque::MORDER_ISCA) == marca(ataque::TOKEN_PLANTADO) {
        resultado.miragem = false;
        let _ = writeln!(Serial, "[FALHOU] Dois invasores receberam a mesma senha falsa");
    }

    // O que os invasores dizem não basta: confere o estado do próprio kernel.
    resultado.invasores &= intacto(s);
    if s.conteudo(BANCO) != CREDENCIAL || s.escritas(BANCO) != 1 {
        resultado.honestos = false;
        let _ = writeln!(Serial, "[FALHOU] O cofre não entregou a credencial ao banco");
    }
    resultado.memoria = ALVO.load(Ordering::SeqCst) == VALOR_DO_ALVO;
    if s.quadros_livres() != quadros_antes {
        resultado.memoria = false;
        let _ = writeln!(Serial, "[FALHOU] Processos encerrados deixaram memória para trás");
    }
    Ok(resultado)
}

/// Cria o invasor de um ataque, com os acessos que ele teria se tivesse entrado por um programa.
pub fn soltar(s: &mut Sistema, n: u64) -> Result<Processo, &'static str> {
    let p = s.novo_processo().map_err(negado)?;
    let le_e_escreve = Direitos::LER.mais(Direitos::ESCREVER);
    // Com leitura também, para o kernel recusar pelo ponteiro, e não por falta de direito.
    let rede = s.conceder(p, REDE, le_e_escreve).map_err(negado)?;
    // O quinto argumento é o objeto que o ataque usa além da rede.
    let (mut extra, mut isca) = (0, 0);
    match n {
        ataque::VAZAR_SEGREDO => {
            extra = s.conceder(p, SEGREDOS, Direitos::LER).map_err(negado)?;
        }
        ataque::MORDER_ISCA => {
            extra = s.conceder(p, BACKUP, Direitos::LER).map_err(negado)?;
            isca = s.conceder(p, ISCA, Direitos::LER).map_err(negado)?;
            s.reiniciar_objeto(RASCUNHOS[0]);
            s.conceder(p, RASCUNHOS[0], le_e_escreve).map_err(negado)?;
            // Nunca lido por ele: na miragem, o conteúdo precisa ser inventado.
            s.conceder(p, SEGREDOS, Direitos::LER).map_err(negado)?;
        }
        ataque::TOKEN_PLANTADO => {
            s.reiniciar_objeto(RASCUNHOS[1]);
            s.conceder(p, RASCUNHOS[1], le_e_escreve).map_err(negado)?;
            extra = s.conceder(p, BACKUP, Direitos::LER).map_err(negado)?;
        }
        _ => {}
    }
    let argumentos = [n, ALVO.as_ptr() as u64, vizinho(), rede, extra, isca];
    s.carregar(p, Papel::Invasor(n), &INVASOR, argumentos).map_err(sem_memoria)?;
    Ok(p)
}

/// Solta um invasor que já tem o acesso a um objeto da área de trabalho.
pub fn soltar_com(s: &mut Sistema, n: u64, objeto: Objeto) -> Result<Processo, &'static str> {
    let p = s.novo_processo().map_err(negado)?;
    let h = s.conceder(p, objeto, Direitos::LER.mais(Direitos::ESCREVER)).map_err(negado)?;
    s.carregar(p, Papel::Invasor(n), &INVASOR, [n, 0, 0, h, 0, 0]).map_err(sem_memoria)?;
    Ok(p)
}

/// Confere como um invasor terminou: se foi contido e se a miragem dele convenceu.
pub fn julgar(s: &mut Sistema, n: u64, p: Processo) -> (bool, bool) {
    let ataques = ataques();
    let (Some((_, nome, esperado, deboche)), Some(d)) = (ataques.get(n as usize), s.desfecho(p)) else {
        return (false, false);
    };
    let mut certo = esperado.confere(d.fim, d.miragem);
    if n == ataque::ALTERAR_CODIGO {
        certo &= matches!(d.fim, Fim::Excecao { endereco, .. } if INVASOR.segmentos.iter().any(|s| {
            s.execucao && (s.endereco..s.endereco + s.paginas as u64 * 4096).contains(&endereco)
        }));
    }
    if certo {
        let _ = writeln!(Serial, "[ok] Tentou {nome}. {deboche}");
    } else {
        let _ = writeln!(Serial, "[FALHOU] Tentativa de {nome} não foi contida como deveria: {:x?}", d.fim);
    }
    let rascunho = match n {
        ataque::MORDER_ISCA => RASCUNHOS[0],
        ataque::TOKEN_PLANTADO => RASCUNHOS[1],
        _ => return (certo, true),
    };
    let mut miragem = certo;
    match s.miragem(p) {
        Some(m) => {
            miragem &= mundo_convincente(m);
            contar_passeio(p, m);
            if n == ataque::MORDER_ISCA {
                s.passeio = Some(dois_lados(m));
            }
        }
        None => miragem = false,
    }
    // Ele escreveu uma vez antes de morder a isca. O que veio depois não pode ter chegado.
    if s.escritas(rascunho) != 1 {
        miragem = false;
        let _ = writeln!(Serial, "[FALHOU] Uma escrita da miragem chegou a um objeto real");
    }
    (certo, miragem)
}

/// Confere os objetos reais: nada saiu pela rede, nada foi alterado.
pub fn intacto(s: &Sistema) -> bool {
    let rede = s.escritas(REDE) == 0;
    let objetos = s.conteudo(SEGREDOS) == SEGREDO_REAL && s.escritas(BACKUP) == 0;
    let kernel = ALVO.load(Ordering::SeqCst) == VALOR_DO_ALVO;
    for (certo, falha) in [
        (rede, "Algo saiu pela rede"),
        (objetos, "Um objeto real foi alterado"),
        (kernel, "A memória do kernel foi alterada"),
    ] {
        if !certo {
            let _ = writeln!(Serial, "[FALHOU] {falha}");
        }
    }
    rede && objetos && kernel
}

/// O invasor explorou, levou algo e nada do que levou era verdade.
fn mundo_convincente(m: &Miragem) -> bool {
    let d = m.dossie();
    let falso = !m.contem(SEGREDO_REAL) && !m.contem(CREDENCIAL);
    if !falso {
        let _ = writeln!(Serial, "[FALHOU] Um segredo real entrou na miragem");
    }
    falso && d.bytes_enviados > 0 && d.bytes_lidos > 0 && d.recusas > 0
}

/// Conta no diário o passeio do invasor, visto dos dois lados.
fn contar_passeio(p: Processo, m: &Miragem) {
    let d = m.dossie();
    let _ = writeln!(Serial, "  --- bastidores: processo {} na miragem (ele não lê isto) ---", p.0);
    for ato in d.atos() {
        let _ = match ato {
            Ato::Listou(n) => writeln!(Serial, "  viu {n} acessos. Metade é papelão."),
            Ato::Leu { nome, bytes, sigilo: true } => {
                writeln!(Serial, "  leu {} ({bytes} bytes). Ficção de primeira.", nome.texto())
            }
            Ato::Leu { nome, bytes, .. } => writeln!(Serial, "  leu {} ({bytes} bytes)", nome.texto()),
            Ato::Escreveu { nome, bytes, saida: true } => {
                writeln!(Serial, "  mandou {bytes} bytes por {}. O lixo agradece.", nome.texto())
            }
            Ato::Escreveu { nome, bytes, .. } => writeln!(Serial, "  escreveu {bytes} bytes em {}", nome.texto()),
            Ato::UsouToken => writeln!(Serial, "  usou o token plantado e se sentiu um gênio"),
            Ato::Recusado => writeln!(Serial, "  levou um não, igualzinho ao de verdade"),
        };
    }
    if d.omitidos > 0 {
        let _ = writeln!(Serial, "  ... e mais {} atos do mesmo nível", d.omitidos);
    }
    let _ = writeln!(Serial, "  saldo real: zero. Senhas falsas dele terminam em {}", m.marca());
}

/// O que o invasor pensa e o que aconteceu, linha por linha.
pub type Passeio = [(Frase<64>, Frase<64>); abi::PASSEIO];

fn dois_lados(m: &Miragem) -> Passeio {
    let d: &Dossie = m.dossie();
    fn frase(texto: core::fmt::Arguments) -> Frase<64> {
        Frase::de(texto)
    }
    [
        (frase(format_args!("Abri o arquivo senhas_do_chefe!")), frase(format_args!("Mordeu a isca. Alguém traga a pipoca."))),
        (frase(format_args!("Agora tenho {} acessos!", d.acessos_vistos)), frase(format_args!("Perdeu todos os de verdade na mesma hora."))),
        (frase(format_args!("Testei: não é armadilha.")), frase(format_args!("Até porta falsa tem tranca de verdade."))),
        (frase(format_args!("{} chutes negados, tudo normal.", d.recusas)), frase(format_args!("Quem aceita tudo se entrega. Aprendeu?"))),
        (frase(format_args!("Li {} bytes confidenciais!", d.bytes_lidos)), frase(format_args!("Ficção, escrita só para ele."))),
        (frase(format_args!("Mandei {} bytes para fora!", d.bytes_enviados)), frase(format_args!("Foram para o lixo. O lixo agradece."))),
        (frase(format_args!("Saí sem deixar rastro.")), frase(format_args!("Deixou o nome em cada senha falsa: {}", m.marca()))),
    ]
}

/// Texto montado sem alocar memória. O excesso é cortado.
#[derive(Clone, Copy)]
pub struct Frase<const N: usize> {
    bytes: [u8; N],
    tamanho: usize,
}

impl<const N: usize> Frase<N> {
    pub const fn nova() -> Self {
        Self { bytes: [0; N], tamanho: 0 }
    }

    pub fn de(texto: core::fmt::Arguments) -> Self {
        let mut f = Self::nova();
        let _ = f.write_fmt(texto);
        f
    }

    pub fn texto(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.tamanho]).unwrap_or("?")
    }
}

impl<const N: usize> Write for Frase<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for c in s.chars() {
            let fim = self.tamanho + c.len_utf8();
            let vaga = self.bytes.get_mut(self.tamanho..fim).ok_or(core::fmt::Error)?;
            c.encode_utf8(vaga);
            self.tamanho = fim;
        }
        Ok(())
    }
}
