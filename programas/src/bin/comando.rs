//! Um comando do terminal. Nasce sem acesso a nada além do que o pedido citou, responde e morre.
#![no_std]
#![no_main]

use core::fmt::{self, Write};
use core::slice;

use escritorio::formula::{calcular, Parada};
use escritorio::linha::contem;
use escritorio::pdf;
use escritorio::planilha::{letra, Planilha, Valor, COLUNAS, LINHAS};
use escritorio::saida::{Frase, Saida};
use programas::janela::{abrir_gaveta, consultar, esperar_bruto, exportar, Gaveta};
use programas::*;

static CONTEUDO: Unico<[u8; GAVETA]> = Unico::novo([0; GAVETA]);
static ARQUIVO: Unico<[u8; EXPORTACAO_MAXIMA]> = Unico::novo([0; EXPORTACAO_MAXIMA]);
static FOLHA: Unico<Planilha> = Unico::novo(Planilha::nova());

const DESTAQUE: &str = "\u{2}";
const GRAVE: &str = "\u{3}";
/// Pedaços menores que a resposta máxima de uma vez, para o terminal acompanhar.
struct Resposta(u64);

impl Write for Resposta {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let mut resto = s.as_bytes();
        while !resto.is_empty() {
            let n = resto.len().min(MENSAGEM);
            match chamar(DIZER, self.0, resto.as_ptr() as u64, n as u64) {
                NEGADO => return Err(fmt::Error),
                // O terminal ainda não leu o que já foi dito.
                0 => descansar(1),
                foi => resto = &resto[foi as usize..],
            }
        }
        Ok(())
    }
}

fn descansar(pulsos: u64) {
    esperar_bruto(Some(pulsos));
}

#[no_mangle]
extern "sysv64" fn efi_main(resposta: u64, a: u64, b: u64, id: u64, n: u64) -> ! {
    // SAFETY: o kernel mapeou aqui o texto do pedido, só para leitura.
    let pedido = unsafe { slice::from_raw_parts(PEDIDO as *const u8, MENSAGEM) };
    let fim = pedido.iter().position(|b| *b == 0).unwrap_or(MENSAGEM);
    let texto = core::str::from_utf8(&pedido[..fim]).unwrap_or("");
    let mut r = Resposta(resposta);
    let feito = match id as u32 {
        comando::FOLHAS => listar(&mut r, a, false),
        comando::PLANILHAS => listar(&mut r, a, true),
        comando::MOSTRAR_FOLHA => mostrar_folha(&mut r, a, n as usize),
        comando::MOSTRAR_PLANILHA => mostrar_planilha(&mut r, a, n as usize),
        comando::PROCURAR => procurar(&mut r, a, texto),
        comando::CALCULAR => conta(&mut r, texto),
        comando::EXPORTAR_FOLHA => exportar_folha(&mut r, a, b, n as usize),
        comando::EXPORTAR_PLANILHA => exportar_planilha(&mut r, a, b, n as usize),
        comando::SOLTAR => soltar(&mut r, a, b),
        comando::ALERTAS => alertas(&mut r, a),
        comando::LAUDOS => laudos(&mut r, a),
        comando::REGRAS => regras(&mut r, a),
        comando::PROCESSOS => processos(&mut r, a),
        comando::EXAMINAR => pasta(&mut r, a),
        comando::ABRIR => abrir(&mut r, a, n),
        _ => Err(fmt::Error),
    };
    sair(if feito.is_ok() { saida::CERTO } else { saida::ERRADO })
}

/// O conteúdo de uma gaveta. Se não der para ler, explica e devolve vazio.
fn ler_gaveta<'a>(r: &mut Resposta, h: u64, n: usize, destino: &'a mut [u8; GAVETA]) -> Result<&'a str, fmt::Error> {
    match abrir_gaveta(h, n, destino) {
        Gaveta::Texto(t) => return Ok(t),
        Gaveta::Adulterada => writeln!(r, "{GRAVE}A número {} foi alterada por fora. Não vou confiar nela.", n + 1)?,
        Gaveta::SemDisco => writeln!(r, "{GRAVE}O disco cifrado não está aberto.")?,
    }
    Ok("")
}

fn listar(r: &mut Resposta, h: u64, planilhas: bool) -> fmt::Result {
    let conteudo = CONTEUDO.tomar();
    for n in 0..GAVETAS_POR_PROGRAMA {
        let texto = ler_gaveta(r, h, n, conteudo)?;
        write!(r, "{:>3}  ", n + 1)?;
        if texto.trim().is_empty() {
            writeln!(r, "(em branco)")?;
        } else if planilhas {
            writeln!(r, "{} células preenchidas", texto.lines().count())?;
        } else {
            let nome = texto.lines().map(|l| l.trim_start_matches("# ").trim()).find(|l| !l.is_empty());
            let palavras = texto.split_whitespace().filter(|p| *p != "#").count();
            writeln!(r, "{:.40}  ({palavras} palavras)", nome.unwrap_or(""))?;
        }
    }
    Ok(())
}

fn mostrar_folha(r: &mut Resposta, h: u64, n: usize) -> fmt::Result {
    let texto = ler_gaveta(r, h, n, CONTEUDO.tomar())?;
    if texto.is_empty() {
        return writeln!(r, "A folha {} está em branco.", n + 1);
    }
    for linha in texto.lines() {
        match linha.strip_prefix("# ") {
            Some(titulo) => writeln!(r, "{DESTAQUE}{titulo}")?,
            None => writeln!(r, "{linha}")?,
        }
    }
    Ok(())
}

fn abrir_planilha(r: &mut Resposta, h: u64, n: usize) -> Result<&'static mut Planilha, fmt::Error> {
    let folha = FOLHA.tomar();
    let texto = ler_gaveta(r, h, n, CONTEUDO.tomar())?;
    folha.carregar(texto);
    Ok(folha)
}

fn mostrar_planilha(r: &mut Resposta, h: u64, n: usize) -> fmt::Result {
    let p = abrir_planilha(r, h, n)?;
    let mut vazia = true;
    for linha in 0..LINHAS {
        for coluna in 0..COLUNAS {
            let celula = (coluna, linha);
            let nome = Frase::<8>::de(format_args!("{}{}", letra(coluna), linha + 1));
            match p.valor(celula) {
                Valor::Vazio | Valor::Pendente => continue,
                Valor::Texto => writeln!(r, "{:>4}  {}", nome.texto(), p.conteudo(celula))?,
                Valor::Numero(v) if p.conteudo(celula).starts_with('=') => {
                    writeln!(r, "{:>4}  {v}   ({})", nome.texto(), p.conteudo(celula))?
                }
                Valor::Numero(v) => writeln!(r, "{:>4}  {v}", nome.texto())?,
                Valor::Erro(e) => writeln!(r, "{:>4}  {}", nome.texto(), e.texto())?,
            }
            vazia = false;
        }
    }
    if vazia { writeln!(r, "A planilha {} está em branco.", n + 1) } else { Ok(()) }
}

fn procurar(r: &mut Resposta, h: u64, busca: &str) -> fmt::Result {
    let conteudo = CONTEUDO.tomar();
    let mut achados = 0;
    for n in 0..GAVETAS_POR_PROGRAMA {
        let texto = ler_gaveta(r, h, n, conteudo)?;
        for linha in texto.lines().filter(|l| contem(l, busca)) {
            achados += 1;
            writeln!(r, "folha {}:  {:.90}", n + 1, linha.trim())?;
        }
    }
    match achados {
        0 => writeln!(r, "Não achei \"{busca}\" em nenhuma folha."),
        1 => writeln!(r, "{DESTAQUE}1 linha."),
        n => writeln!(r, "{DESTAQUE}{n} linhas."),
    }
}

fn conta(r: &mut Resposta, texto: &str) -> fmt::Result {
    // "15% de 1.250" é o jeito falado de escrever "15% * 1.250".
    let mut formula = Frase::<MENSAGEM>::nova();
    let mut partes = texto.split("% de ");
    partes.next().unwrap_or("").chars().all(|c| formula.letra(c));
    for parte in partes {
        "%*".chars().chain(parte.chars()).all(|c| formula.letra(c));
    }
    match calcular(formula.texto(), &mut |_| Ok(None)) {
        Ok(n) => writeln!(r, "{DESTAQUE}{texto} = {n}"),
        Err(Parada::Erro(e)) => writeln!(r, "Assim não dá: {}", e.texto()),
        Err(Parada::Espera) => Err(fmt::Error),
    }
}

fn exportar_folha(r: &mut Resposta, gavetas: u64, saida: u64, n: usize) -> fmt::Result {
    let texto = ler_gaveta(r, gavetas, n, CONTEUDO.tomar())?;
    if texto.trim().is_empty() {
        return writeln!(r, "A folha {} está em branco. Não precisa de PDF.", n + 1);
    }
    let arquivo = ARQUIVO.tomar();
    let mut s = Saida::nova(arquivo);
    pdf::exportar(texto, None, &mut s)?;
    let tamanho = s.len();
    writeln!(r, "Falta o seu clique na janela que apareceu.")?;
    writeln!(r, "{DESTAQUE}{}", exportar(saida, PDF, &arquivo[..tamanho]))
}

fn exportar_planilha(r: &mut Resposta, gavetas: u64, saida: u64, n: usize) -> fmt::Result {
    let p = abrir_planilha(r, gavetas, n)?;
    let arquivo = ARQUIVO.tomar();
    let mut s = Saida::nova(arquivo);
    p.csv(&mut s)?;
    let tamanho = s.len();
    writeln!(r, "Falta o seu clique na janela que apareceu.")?;
    writeln!(r, "{DESTAQUE}{}", exportar(saida, CSV, &arquivo[..tamanho]))
}

/// Campos do resumo do Vigia que são números.
fn resumo(vigia: u64) -> [u32; 8] {
    let mut ficha = [0; FICHA];
    let mut campos = consultar(vigia, assunto::RESUMO, &mut ficha).lines().map(|c| c.parse().unwrap_or(0));
    core::array::from_fn(|_| campos.next().unwrap_or(0))
}

fn soltar(r: &mut Resposta, laboratorio: u64, vigia: u64) -> fmt::Result {
    if chamar(SOLTAR, laboratorio, TODOS, 0) == NEGADO {
        return writeln!(r, "Já tem uma briga em andamento. Uma de cada vez.");
    }
    writeln!(r, "Soltando os {ATAQUES}. São ataques reais, contra este sistema.")?;
    let mut contados = 0;
    loop {
        let [_, _, contidos, escaparam, correndo, ..] = resumo(vigia);
        while contados < contidos + escaparam {
            let mut texto = [0; MENSAGEM];
            let n = chamar(DESCREVER, laboratorio, contados as u64, texto.as_mut_ptr() as u64);
            let texto = texto.get(..n as usize).and_then(|t| core::str::from_utf8(t).ok()).unwrap_or("?");
            contados += 1;
            writeln!(r, "{contados:>3}  {}", texto.lines().next().unwrap_or("?"))?;
        }
        if correndo == 0 {
            return if escaparam == 0 {
                writeln!(r, "{DESTAQUE}{contidos} entraram, nenhum levou nada.")
            } else {
                writeln!(r, "{GRAVE}ESCAPOU {escaparam}. Desligue o sistema.")
            };
        }
        descansar(4);
    }
}

fn alertas(r: &mut Resposta, vigia: u64) -> fmt::Result {
    let mut ficha = [0; FICHA];
    for n in 0..12 {
        let mut c = consultar(vigia, assunto::INCIDENTE | n, &mut ficha).lines();
        let mut campo = || c.next().unwrap_or("");
        let [numero, gravidade, tecnica, quem, titulo, sinais, reacao, segundos] = core::array::from_fn(|_| campo());
        if numero.is_empty() {
            return if n == 0 { writeln!(r, "Nada estranho até agora.") } else { Ok(()) };
        }
        let cor = if gravidade.parse().unwrap_or(0) >= 12 { GRAVE } else { DESTAQUE };
        writeln!(r, "{cor}#{numero}  {titulo}")?;
        writeln!(r, "     {quem}, há {segundos} s, {sinais} sinais, {tecnica}. Reação: {reacao}.")?;
    }
    Ok(())
}

fn laudos(r: &mut Resposta, vigia: u64) -> fmt::Result {
    let mut ficha = [0; FICHA];
    for n in 0..8 {
        let mut c = consultar(vigia, assunto::LAUDO | n, &mut ficha).lines();
        let mut campo = || c.next().unwrap_or("");
        let [veredito, nome, tipo, impressao, motivos] = core::array::from_fn(|_| campo());
        let (cor, conclusao) = match veredito {
            "0" => (DESTAQUE, "não encontrei nada"),
            "1" => (GRAVE, "SUSPEITO"),
            "2" => (GRAVE, "PERIGOSO"),
            "3" => (GRAVE, "não consegui examinar"),
            _ if n == 0 => return writeln!(r, "Nenhum arquivo examinado ainda. Escreva \"examinar\"."),
            _ => return Ok(()),
        };
        writeln!(r, "{cor}{nome}: {conclusao}")?;
        writeln!(r, "     {tipo}, SHA-256 {:.16}…", impressao)?;
        if !motivos.is_empty() {
            writeln!(r, "     {motivos}")?;
        }
    }
    Ok(())
}

fn regras(r: &mut Resposta, vigia: u64) -> fmt::Result {
    let mut ficha = [0; FICHA];
    let mut c = consultar(vigia, assunto::RESUMO, &mut ficha).lines().skip(5);
    let (versao, data, quantas) = (c.next().unwrap_or("0"), c.next().unwrap_or(""), c.next().unwrap_or("0"));
    if versao == "0" {
        writeln!(r, "Só as regras que vieram com o sistema.")?;
    } else {
        writeln!(r, "{DESTAQUE}Pacote versão {versao}, de {data}: {quantas} regras a mais.")?;
    }
    writeln!(r, "Para atualizar, ponha o pacote na pasta Panthera OS\\Regras, no Windows.")?;
    writeln!(r, "Só entra pacote com a assinatura da dona, e nunca um mais antigo.")
}

fn processos(r: &mut Resposta, vigia: u64) -> fmt::Result {
    let mut ficha = [0; FICHA];
    for n in 0..24 {
        let (nome, acessos) = consultar(vigia, assunto::PROCESSO | n, &mut ficha).split_once('\n').unwrap_or(("", ""));
        if !nome.is_empty() {
            writeln!(r, "{n:>3}  {nome}")?;
            writeln!(r, "     alcança: {}", if acessos.is_empty() { "nada" } else { acessos })?;
        }
    }
    Ok(())
}

fn pasta(r: &mut Resposta, h: u64) -> fmt::Result {
    if chamar(MOSTRAR_PASTA, h, 0, 0) == NEGADO {
        return writeln!(r, "Sem passagem para o Windows. Abra pelo ícone do Panthera OS.");
    }
    writeln!(r, "Abri a pasta no Windows. O que você soltar nela eu examino, sem executar.")
}

fn abrir(r: &mut Resposta, h: u64, n: u64) -> fmt::Result {
    let nome = programa::NOMES.get(n as usize).copied().unwrap_or("?");
    if chamar(INICIAR, h, n, 0) == NEGADO {
        return writeln!(r, "{nome} já está aberto. Olhe na barra.");
    }
    writeln!(r, "Abrindo {nome}.")
}
