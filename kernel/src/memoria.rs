//! Quadros físicos e tabelas de páginas.
//!
//! O kernel enxerga a memória física nos mesmos endereços (identidade), sempre em páginas
//! de supervisor. Os programas vivem em uma faixa própria, a única com páginas de usuário.
use core::ptr;

use crate::uefi::Regiao;

pub const PAGINA: usize = 4096;
/// Entrada da tabela raiz reservada aos programas: 512 GiB a partir de `INICIO_USUARIO`.
const FAIXA_USUARIO: usize = 200;
pub const INICIO_USUARIO: u64 = (FAIXA_USUARIO as u64) << 39;
const FIM_USUARIO: u64 = INICIO_USUARIO + (1 << 39);

pub const QUADROS: usize = 40_960;

const PRESENTE: u64 = 1;
const ESCRITA: u64 = 1 << 1;
const USUARIO: u64 = 1 << 2;
/// Bit livre para o sistema: a página é de outro processo e não é liberada com este mapa.
const EMPRESTADA: u64 = 1 << 9;
const SEM_CACHE: u64 = 1 << 3 | 1 << 4;
/// Escolhe o tipo de memória que `cpu::ativar` pôs na segunda posição.
const JUNTA_ESCRITAS: u64 = 1 << 3;
const SEM_EXECUCAO: u64 = 1 << 63;
const ENDERECO: u64 = 0x000F_FFFF_FFFF_F000;

#[derive(Debug)]
pub enum Falha {
    SemMemoria,
    EnderecoInvalido,
    JaMapeado,
    /// Pedido de página gravável e executável ao mesmo tempo.
    EscritaComExecucao,
}

#[derive(Clone, Copy)]
pub enum Permissao {
    Leitura,
    Escrita,
    Execucao,
    Dispositivo,
    /// Memória de vídeo, em que o processador junta as escritas.
    Video,
}

impl Permissao {
    pub fn de(escrita: bool, execucao: bool) -> Result<Self, Falha> {
        match (escrita, execucao) {
            (false, false) => Ok(Self::Leitura),
            (true, false) => Ok(Self::Escrita),
            (false, true) => Ok(Self::Execucao),
            (true, true) => Err(Falha::EscritaComExecucao),
        }
    }

    fn bits(self) -> u64 {
        match self {
            Self::Leitura => SEM_EXECUCAO,
            Self::Escrita => ESCRITA | SEM_EXECUCAO,
            Self::Execucao => 0,
            Self::Video => ESCRITA | JUNTA_ESCRITAS | SEM_EXECUCAO,
            Self::Dispositivo => ESCRITA | SEM_CACHE | SEM_EXECUCAO,
        }
    }
}

type Tabela = [u64; 512];

/// Dono único da reserva de memória física.
pub struct Quadros {
    base: u64,
    usados: [bool; QUADROS],
    /// Onde começar a procurar o próximo quadro livre.
    proximo: usize,
}

impl Quadros {
    /// # Safety
    /// A região precisa ter `QUADROS` páginas, não ter outro dono e estar mapeada em identidade.
    pub unsafe fn novos(regiao: Regiao) -> Self {
        assert!(regiao.paginas >= QUADROS && (regiao.base as usize).is_multiple_of(PAGINA));
        Self { base: regiao.base, usados: [false; QUADROS], proximo: 0 }
    }

    /// Entrega um quadro zerado.
    fn alocar(&mut self) -> Result<u64, Falha> {
        let ordem = (self.proximo..QUADROS).chain(0..self.proximo);
        let i = ordem.into_iter().find(|i| !self.usados[*i]).ok_or(Falha::SemMemoria)?;
        self.usados[i] = true;
        self.proximo = (i + 1) % QUADROS;
        let quadro = self.base + (i * PAGINA) as u64;
        // SAFETY: o quadro pertence à reserva e estava livre.
        unsafe { ptr::write_bytes(quadro as *mut u8, 0, PAGINA) };
        Ok(quadro)
    }

    /// Separa quadros seguidos e zerados, que não voltam mais. São para aparelhos com DMA.
    pub fn reservar(&mut self, quantos: usize) -> Option<u64> {
        let i = (0..=QUADROS.checked_sub(quantos)?).rev().find(|i| self.usados[*i..][..quantos].iter().all(|u| !u))?;
        self.usados[i..][..quantos].fill(true);
        let inicio = self.base + (i * PAGINA) as u64;
        // SAFETY: os quadros pertencem à reserva e estavam livres.
        unsafe { ptr::write_bytes(inicio as *mut u8, 0, quantos * PAGINA) };
        Some(inicio)
    }

    /// Apaga e devolve um quadro. O próximo dono não encontra nada do anterior.
    fn liberar(&mut self, quadro: u64) {
        let i = (quadro - self.base) as usize / PAGINA;
        assert!(self.usados[i], "quadro liberado duas vezes");
        // SAFETY: o quadro pertence à reserva e deixou de ser usado.
        unsafe { ptr::write_bytes(quadro as *mut u8, 0, PAGINA) };
        self.usados[i] = false;
    }

    pub fn livres(&self) -> usize {
        self.usados.iter().filter(|u| !**u).count()
    }
}

/// Um espaço de endereços.
pub struct Mapa {
    raiz: u64,
}

impl Mapa {
    pub fn novo(quadros: &mut Quadros) -> Result<Self, Falha> {
        Ok(Self { raiz: quadros.alocar()? })
    }

    /// Cria o espaço de um processo: o kernel, invisível a ele, e uma faixa própria vazia.
    pub fn de_processo(kernel: &Mapa, quadros: &mut Quadros) -> Result<Self, Falha> {
        let mut mapa = Self::novo(quadros)?;
        *mapa.tabela_raiz() = *ler_tabela(kernel.raiz);
        assert_eq!(mapa.tabela_raiz()[FAIXA_USUARIO], 0, "kernel na faixa dos programas");
        Ok(mapa)
    }

    pub fn raiz(&self) -> u64 {
        self.raiz
    }

    fn tabela_raiz(&mut self) -> &mut Tabela {
        // SAFETY: a raiz é um quadro exclusivo deste mapa, e `&mut self` impede outro acesso.
        unsafe { &mut *(self.raiz as *mut Tabela) }
    }

    /// Mapeia memória do kernel em identidade.
    pub fn mapear_kernel(
        &mut self,
        quadros: &mut Quadros,
        inicio: u64,
        tamanho: usize,
        permissao: Permissao,
    ) -> Result<(), Falha> {
        let fim = inicio.checked_add(tamanho as u64).ok_or(Falha::EnderecoInvalido)?;
        let mut pagina = inicio & !(PAGINA as u64 - 1);
        while pagina < fim {
            if pagina >= 1 << 47 || (INICIO_USUARIO..FIM_USUARIO).contains(&pagina) {
                return Err(Falha::EnderecoInvalido);
            }
            self.mapear(quadros, pagina, pagina, permissao.bits(), 0)?;
            pagina += PAGINA as u64;
        }
        Ok(())
    }

    /// Aloca páginas novas para um programa e copia os dados iniciais.
    pub fn mapear_usuario(
        &mut self,
        quadros: &mut Quadros,
        inicio: u64,
        paginas: usize,
        permissao: Permissao,
        dados: &[u8],
    ) -> Result<(), Falha> {
        let dentro = inicio >= INICIO_USUARIO
            && inicio.is_multiple_of(PAGINA as u64)
            && inicio.checked_add((paginas * PAGINA) as u64).is_some_and(|f| f <= FIM_USUARIO);
        if !dentro || dados.len() > paginas * PAGINA {
            return Err(Falha::EnderecoInvalido);
        }
        for i in 0..paginas {
            let quadro = quadros.alocar()?;
            let trecho = dados.get(i * PAGINA..).unwrap_or(&[]);
            let trecho = &trecho[..trecho.len().min(PAGINA)];
            // SAFETY: o quadro acabou de ser alocado e tem uma página inteira.
            unsafe { ptr::copy_nonoverlapping(trecho.as_ptr(), quadro as *mut u8, trecho.len()) };
            let endereco = inicio + (i * PAGINA) as u64;
            if let Err(e) = self.mapear(quadros, endereco, quadro, permissao.bits() | USUARIO, USUARIO) {
                quadros.liberar(quadro);
                return Err(e);
            }
        }
        Ok(())
    }

    fn mapear(
        &mut self,
        quadros: &mut Quadros,
        endereco: u64,
        quadro: u64,
        bits: u64,
        bits_do_caminho: u64,
    ) -> Result<(), Falha> {
        let mut tabela = self.tabela_raiz();
        for nivel in [3, 2, 1] {
            let entrada = &mut tabela[indice(endereco, nivel)];
            if *entrada & PRESENTE == 0 {
                *entrada = quadros.alocar()? | PRESENTE | ESCRITA | bits_do_caminho;
            }
            // SAFETY: a entrada aponta para uma tabela criada aqui e exclusiva deste mapa:
            // só o mapa do kernel mapeia fora da faixa de usuário, e antes de ser copiado.
            tabela = unsafe { &mut *((*entrada & ENDERECO) as *mut Tabela) };
        }
        let entrada = &mut tabela[indice(endereco, 0)];
        if *entrada & PRESENTE != 0 {
            return Err(Falha::JaMapeado);
        }
        *entrada = quadro | bits | PRESENTE;
        Ok(())
    }

    /// Endereço físico de um byte que o próprio programa poderia acessar.
    fn traduzir(&self, endereco: u64, escrita: bool) -> Option<u64> {
        if !(INICIO_USUARIO..FIM_USUARIO).contains(&endereco) {
            return None;
        }
        let exigido = PRESENTE | USUARIO | if escrita { ESCRITA } else { 0 };
        let mut quadro = self.raiz;
        for nivel in [3, 2, 1, 0] {
            let entrada = ler_tabela(quadro)[indice(endereco, nivel)];
            if entrada & exigido != exigido {
                return None;
            }
            quadro = entrada & ENDERECO;
        }
        Some(quadro + (endereco & (PAGINA as u64 - 1)))
    }

    /// Diz se o programa pode acessar o trecho inteiro.
    pub fn acessivel(&self, inicio: u64, tamanho: usize, escrita: bool) -> bool {
        let Some(fim) = inicio.checked_add(tamanho as u64) else { return false };
        let mut endereco = inicio;
        while endereco < fim {
            if self.traduzir(endereco, escrita).is_none() {
                return false;
            }
            endereco = (endereco & !(PAGINA as u64 - 1)) + PAGINA as u64;
        }
        true
    }

    /// Copia da memória do programa, sem nunca usar o ponteiro dele diretamente.
    pub fn copiar_de(&self, inicio: u64, destino: &mut [u8]) -> bool {
        if !self.acessivel(inicio, destino.len(), false) {
            return false;
        }
        let mut feitos = 0;
        while feitos < destino.len() {
            let endereco = inicio + feitos as u64;
            let Some(fisico) = self.traduzir(endereco, false) else { return false };
            let n = ate_o_fim_da_pagina(endereco).min(destino.len() - feitos);
            let parte = &mut destino[feitos..feitos + n];
            // SAFETY: `traduzir` devolve um byte de um quadro deste programa, que está parado, e
            // `n` não passa da página.
            unsafe { ptr::copy_nonoverlapping(fisico as *const u8, parte.as_mut_ptr(), n) };
            feitos += n;
        }
        true
    }

    /// Percorre pontos de imagem do programa, um trecho por página, com a posição de cada trecho.
    pub fn percorrer(&self, inicio: u64, pontos: usize, mut f: impl FnMut(usize, &[u32])) -> bool {
        if !inicio.is_multiple_of(4) || !self.acessivel(inicio, pontos * 4, false) {
            return false;
        }
        let mut feitos = 0;
        while feitos < pontos {
            let endereco = inicio + (feitos * 4) as u64;
            let Some(fisico) = self.traduzir(endereco, false) else { return false };
            let n = (ate_o_fim_da_pagina(endereco) / 4).min(pontos - feitos);
            // SAFETY: idem, alinhado a 4 bytes. O programa não roda enquanto o trecho é usado.
            f(feitos, unsafe { core::slice::from_raw_parts(fisico as *const u32, n) });
            feitos += n;
        }
        true
    }

    /// Copia para a memória do programa, respeitando as páginas só de leitura.
    pub fn copiar_para(&mut self, inicio: u64, dados: &[u8]) -> bool {
        if !self.acessivel(inicio, dados.len(), true) {
            return false;
        }
        let mut feitos = 0;
        while feitos < dados.len() {
            let endereco = inicio + feitos as u64;
            let Some(fisico) = self.traduzir(endereco, true) else { return false };
            let n = ate_o_fim_da_pagina(endereco).min(dados.len() - feitos);
            // SAFETY: idem, e a página é gravável pelo próprio programa.
            unsafe { ptr::copy_nonoverlapping(dados[feitos..].as_ptr(), fisico as *mut u8, n) };
            feitos += n;
        }
        true
    }

    /// Mostra páginas de `dono` neste mapa, só para leitura. Continuam sendo dele.
    pub fn emprestar(
        &mut self,
        quadros: &mut Quadros,
        dono: &Mapa,
        origem: u64,
        destino: u64,
        paginas: usize,
    ) -> Result<(), Falha> {
        for i in 0..paginas {
            let passo = (i * PAGINA) as u64;
            let quadro = dono.traduzir(origem + passo, true).ok_or(Falha::EnderecoInvalido)?;
            let bits = Permissao::Leitura.bits() | USUARIO | EMPRESTADA;
            self.mapear(quadros, destino + passo, quadro, bits, USUARIO)?;
        }
        Ok(())
    }

    /// Passa a ser dono de páginas emprestadas que `dono` vai deixar de ter.
    pub fn herdar(&mut self, dono: &mut Mapa, origem: u64, destino: u64, paginas: usize) {
        for i in 0..paginas {
            let passo = (i * PAGINA) as u64;
            let minha = self.folha(destino + passo).expect("página emprestada sumiu");
            let dele = dono.folha(origem + passo).expect("página do dono sumiu");
            assert!(*minha & EMPRESTADA != 0 && *minha & ENDERECO == *dele & ENDERECO, "herança trocada");
            *minha &= !EMPRESTADA;
            *dele = 0;
        }
    }

    /// Apaga páginas próprias deste mapa.
    pub fn descartar(&mut self, quadros: &mut Quadros, inicio: u64, paginas: usize) {
        for i in 0..paginas {
            if let Some(entrada) = self.folha(inicio + (i * PAGINA) as u64) {
                liberar_ramo(core::mem::take(entrada), 0, quadros);
            }
        }
    }

    /// Entrada final de uma página mapeada na faixa de usuário.
    fn folha(&mut self, endereco: u64) -> Option<&mut u64> {
        self.traduzir(endereco, false)?;
        let mut tabela = self.tabela_raiz();
        for nivel in [3, 2, 1] {
            // SAFETY: `traduzir` acabou de percorrer este caminho, e as tabelas da faixa de
            // usuário são exclusivas deste mapa.
            tabela = unsafe { &mut *((tabela[indice(endereco, nivel)] & ENDERECO) as *mut Tabela) };
        }
        Some(&mut tabela[indice(endereco, 0)])
    }

    /// Apaga toda a memória do processo. O mapa não pode estar em uso pelo processador.
    pub fn destruir(mut self, quadros: &mut Quadros) {
        let faixa = self.tabela_raiz()[FAIXA_USUARIO];
        liberar_ramo(faixa, 3, quadros);
        quadros.liberar(self.raiz);
    }
}

fn liberar_ramo(entrada: u64, nivel: usize, quadros: &mut Quadros) {
    if entrada & PRESENTE == 0 || nivel == 0 && entrada & EMPRESTADA != 0 {
        return;
    }
    let quadro = entrada & ENDERECO;
    if nivel > 0 {
        for i in 0..512 {
            liberar_ramo(ler_tabela(quadro)[i], nivel - 1, quadros);
        }
    }
    quadros.liberar(quadro);
}

fn ate_o_fim_da_pagina(endereco: u64) -> usize {
    PAGINA - (endereco as usize & (PAGINA - 1))
}

fn indice(endereco: u64, nivel: usize) -> usize {
    (endereco >> (12 + 9 * nivel)) as usize & 511
}

fn ler_tabela<'a>(quadro: u64) -> &'a Tabela {
    // SAFETY: só recebe quadros de tabelas vivas, alinhados e zerados na alocação. Quem chama
    // não guarda a referência além da leitura, e não há outro núcleo de processador ativo.
    unsafe { &*(quadro as *const Tabela) }
}
