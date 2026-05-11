use anchor_lang::{solana_program::program_pack::Pack, InstructionData, ToAccountMetas, solana_program::{instruction::Instruction}};
use anchor_spl::{associated_token, token::spl_token, associated_token::{ ID as ASSOCIATED_TOKEN_PROGRAM_ID}};
use litesvm_token::{CreateAssociatedTokenAccount, CreateMint, MintTo};
use solana_keypair::Keypair;
use solana_message::{AccountMeta, Message};
use solana_signer::Signer;
use solana_transaction::Transaction;


use crate::constants::{ESCROW_SEED};

use super::helper::setup;

#[test]
fn test_take() {
    let (mut program, payer) = setup();
    // Ensure payer has enough SOL to pay fees in LiteSVM
    program.airdrop(&payer.pubkey(), 10_000_000_000).unwrap();
    let maker = payer.pubkey();
    let taker = Keypair::new();

    program
        .airdrop(&taker.pubkey(), 10 * 1_000_000_000)
        .expect("Failed to airdrop SOL to taker");

    let mint_a = CreateMint::new(&mut program, &payer)
        .decimals(6)
        .authority(&maker)
        .send()
        .unwrap();

    let mint_b = CreateMint::new(&mut program, &taker)
        .decimals(6)
        .authority(&taker.pubkey())
        .send()
        .unwrap();

    let maker_ata_a = CreateAssociatedTokenAccount::new(&mut program, &payer, &mint_a)
        .owner(&maker)
        .send()
        .unwrap();

    let taker_ata_a = CreateAssociatedTokenAccount::new(&mut program, &taker, &mint_a)
        .owner(&taker.pubkey())
        .send()
        .unwrap();

    let taker_ata_b = CreateAssociatedTokenAccount::new(&mut program, &taker, &mint_b)
        .owner(&taker.pubkey())
        .send()
        .unwrap();

    let maker_ata_b = CreateAssociatedTokenAccount::new(&mut program, &payer, &mint_b)
        .owner(&maker)
        .send()
        .unwrap();

    MintTo::new(&mut program, &payer, &mint_a, &maker_ata_a, 1000000000)
        .send()
        .unwrap();

    MintTo::new(&mut program, &taker, &mint_b, &taker_ata_b, 1000000000)
        .send()
        .unwrap();

    let escrow = anchor_lang::prelude::Pubkey::find_program_address(
        &[ESCROW_SEED, maker.as_ref(), &123u64.to_le_bytes()],
        &crate::id(),
    )
    .0;

    let vault = associated_token::get_associated_token_address(&escrow, &mint_a);

    let asspciated_token_program = ASSOCIATED_TOKEN_PROGRAM_ID;
    let token_program = spl_token::ID;
    let system_program = anchor_lang::system_program::ID;

    let make_accounts = crate::accounts::Make {
        maker: maker,
        mint_a: mint_a,
        mint_b: mint_b,
        maker_ata_a: maker_ata_a,
        escrow,
        vault,
        associated_token_program: asspciated_token_program,
        token_program,
        system_program,
    }
    .to_account_metas(None);

    let make_ix = Instruction {
        program_id: crate::id(),
        accounts: make_accounts
            .into_iter()
            .map(|m| AccountMeta {
                pubkey:m.pubkey,
                is_signer: m.is_signer,
                is_writable: m.is_writable,
            })
            .collect(),
        data: crate::instruction::Make {
            deposit: 10,
            seed: 123u64,
            receive: 10,
        }
        .data(),
    };

    let message = Message::new(&[make_ix], Some(&payer.pubkey()));
    let recent_blockhash = program.latest_blockhash();
    let transaction = Transaction::new(&[&payer], message, recent_blockhash);
    program.send_transaction(transaction).unwrap();


    let anchor_accounts = crate::accounts::Take {
        maker: maker,
        taker: taker.pubkey(),
        mint_a: mint_a,
        mint_b: mint_b,
        taker_ata_a: taker_ata_a,
        taker_ata_b: taker_ata_b,
        maker_ata_b: maker_ata_b,
        escrow,
        vault,
        associated_token_program: asspciated_token_program,
        token_program,
        system_program,
    }
    .to_account_metas(None);

    let take_ix = Instruction {
        program_id: crate::id(),
        accounts: anchor_accounts
            .into_iter()
            .map(|m| AccountMeta {
                pubkey: m.pubkey,
                is_signer: m.is_signer,
                is_writable: m.is_writable,
            })
            .collect(),
        data: crate::instruction::Take.data(),
    };

    let message = Message::new(&[take_ix], Some(&taker.pubkey()));
    let recent_blockhash = program.latest_blockhash();

    let transaction = Transaction::new(&[&taker], message, recent_blockhash);

    program.send_transaction(transaction).unwrap();

    let taker_ata_a_account = program.get_account(&taker_ata_a).unwrap();
    let taker_ata_a_data = spl_token::state::Account::unpack(&taker_ata_a_account.data).unwrap();
    assert_eq!(taker_ata_a_data.amount, 10);
    assert_eq!(taker_ata_a_data.owner, taker.pubkey());
    assert_eq!(taker_ata_a_data.mint, mint_a);

    let maker_ata_b_account = program
        .get_account(&&maker_ata_b)
        .unwrap();
    let maker_ata_b_data = spl_token::state::Account::unpack(&maker_ata_b_account.data).unwrap();
    assert_eq!(maker_ata_b_data.amount, 10);
    assert_eq!(maker_ata_b_data.owner, maker);
    assert_eq!(maker_ata_b_data.mint, mint_b);

    let taker_ata_b_account = program
        .get_account(&&taker_ata_b)
        .unwrap();
    let taker_ata_b_data = spl_token::state::Account::unpack(&taker_ata_b_account.data).unwrap();
    assert_eq!(taker_ata_b_data.amount, 1000000000 - 10);

    let vault_account = program.get_account(&vault);
    assert!(vault_account.is_none(), "Vault should be closed");

    let taker_ata_b_data = spl_token::state::Account::unpack(&taker_ata_b_account.data).unwrap();
    assert_eq!(taker_ata_b_data.amount, 1000000000 - 10);

    let vault_account = program.get_account(&vault);
    assert!(vault_account.is_none(), "Vault should be closed");

    let escrow_account = program.get_account(&escrow);
    assert!(escrow_account.is_none(), "Escrow should be closed");
}

#[test]
fn test_take_insufficient_taker_balance() {
    let (mut program, payer) = setup();
    program.airdrop(&payer.pubkey(), 10_000_000_000).unwrap();
    let maker = payer.pubkey();
    let taker = Keypair::new();

    program
        .airdrop(&taker.pubkey(), 10 * 1_000_000_000)
        .expect("Failed to airdrop SOL to taker");

    let mint_a = CreateMint::new(&mut program, &payer)
        .decimals(6)
        .authority(&maker)
        .send()
        .unwrap();

    let mint_b = CreateMint::new(&mut program, &taker)
        .decimals(6)
        .authority(&taker.pubkey())
        .send()
        .unwrap();

    let maker_ata_a = CreateAssociatedTokenAccount::new(&mut program, &payer, &mint_a)
        .owner(&maker)
        .send()
        .unwrap();

    let taker_ata_a = CreateAssociatedTokenAccount::new(&mut program, &taker, &mint_a)
        .owner(&taker.pubkey())
        .send()
        .unwrap();

    let taker_ata_b = CreateAssociatedTokenAccount::new(&mut program, &taker, &mint_b)
        .owner(&taker.pubkey())
        .send()
        .unwrap();

    let maker_ata_b = CreateAssociatedTokenAccount::new(&mut program, &payer, &mint_b)
        .owner(&maker)
        .send()
        .unwrap();

    MintTo::new(&mut program, &payer, &mint_a, &maker_ata_a, 1000000000)
        .send()
        .unwrap();

    // Do NOT mint tokens to taker_ata_b - taker has 0 balance
    
    let escrow = anchor_lang::prelude::Pubkey::find_program_address(
        &[ESCROW_SEED, maker.as_ref(), &123u64.to_le_bytes()],
        &crate::id(),
    )
    .0;

    let vault = associated_token::get_associated_token_address(&escrow, &mint_a);

    let asspciated_token_program = ASSOCIATED_TOKEN_PROGRAM_ID;
    let token_program = spl_token::ID;
    let system_program = anchor_lang::system_program::ID;

    let make_accounts = crate::accounts::Make {
        maker: maker,
        mint_a: mint_a,
        mint_b: mint_b,
        maker_ata_a: maker_ata_a,
        escrow,
        vault,
        associated_token_program: asspciated_token_program,
        token_program,
        system_program,
    }
    .to_account_metas(None);

    let make_ix = Instruction {
        program_id: crate::id(),
        accounts: make_accounts
            .into_iter()
            .map(|m| AccountMeta {
                pubkey:m.pubkey,
                is_signer: m.is_signer,
                is_writable: m.is_writable,
            })
            .collect(),
        data: crate::instruction::Make {
            deposit: 10,
            seed: 123u64,
            receive: 10,
        }
        .data(),
    };

    let message = Message::new(&[make_ix], Some(&payer.pubkey()));
    let recent_blockhash = program.latest_blockhash();
    let transaction = Transaction::new(&[&payer], message, recent_blockhash);
    program.send_transaction(transaction).unwrap();

    let anchor_accounts = crate::accounts::Take {
        maker: maker,
        taker: taker.pubkey(),
        mint_a: mint_a,
        mint_b: mint_b,
        taker_ata_a: taker_ata_a,
        taker_ata_b: taker_ata_b,
        maker_ata_b: maker_ata_b,
        escrow,
        vault,
        associated_token_program: asspciated_token_program,
        token_program,
        system_program,
    }
    .to_account_metas(None);

    let take_ix = Instruction {
        program_id: crate::id(),
        accounts: anchor_accounts
            .into_iter()
            .map(|m| AccountMeta {
                pubkey: m.pubkey,
                is_signer: m.is_signer,
                is_writable: m.is_writable,
            })
            .collect(),
        data: crate::instruction::Take.data(),
    };

    let message = Message::new(&[take_ix], Some(&taker.pubkey()));
    let recent_blockhash = program.latest_blockhash();

    let transaction = Transaction::new(&[&taker], message, recent_blockhash);

    let res=program.send_transaction(transaction);
    assert!(res.is_err(), "Expected the second take transaction to fail, but it succeeded!");
}
