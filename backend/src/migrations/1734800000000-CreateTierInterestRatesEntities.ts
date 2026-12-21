import { MigrationInterface, QueryRunner, Table, TableIndex, TableForeignKey } from 'typeorm';

/**
 * Migration to create tier interest rates tables.
 * Adds support for balance-based interest rate tiers with bonus APY.
 */
export class CreateTierInterestRatesEntities1734800000000 implements MigrationInterface {
  public async up(queryRunner: QueryRunner): Promise<void> {
    // Create tier_interest_rates table
    await queryRunner.createTable(
      new Table({
        name: 'tier_interest_rates',
        columns: [
          {
            name: 'id',
            type: 'uuid',
            isPrimary: true,
            default: 'uuid_generate_v4()',
          },
          {
            name: 'tier_name',
            type: 'varchar',
            length: '100',
          },
          {
            name: 'description',
            type: 'text',
          },
          {
            name: 'min_balance',
            type: 'varchar',
          },
          {
            name: 'max_balance',
            type: 'varchar',
            isNullable: true,
          },
          {
            name: 'bonus_apy',
            type: 'numeric',
            precision: 10,
            scale: 4,
            default: '0',
          },
          {
            name: 'rate_multiplier',
            type: 'numeric',
            precision: 10,
            scale: 4,
            default: '1.0',
          },
          {
            name: 'tier_priority',
            type: 'integer',
            default: 0,
          },
          {
            name: 'is_active',
            type: 'boolean',
            default: true,
          },
          {
            name: 'badge_color',
            type: 'varchar',
            length: '7',
            isNullable: true,
          },
          {
            name: 'badge_icon',
            type: 'varchar',
            length: '10',
            isNullable: true,
          },
          {
            name: 'notes',
            type: 'text',
            isNullable: true,
          },
          {
            name: 'created_at',
            type: 'timestamptz',
            default: 'now()',
          },
          {
            name: 'updated_at',
            type: 'timestamptz',
            default: 'now()',
          },
        ],
      }),
      true,
    );

    // Create indexes for tier_interest_rates
    await queryRunner.createIndex(
      'tier_interest_rates',
      new TableIndex({
        name: 'IDX_tier_interest_rates_is_active',
        columnNames: ['is_active'],
      }),
    );

    await queryRunner.createIndex(
      'tier_interest_rates',
      new TableIndex({
        name: 'IDX_tier_interest_rates_min_balance',
        columnNames: ['min_balance'],
      }),
    );

    // Create user_balance_tiers table
    await queryRunner.createTable(
      new Table({
        name: 'user_balance_tiers',
        columns: [
          {
            name: 'id',
            type: 'uuid',
            isPrimary: true,
            default: 'uuid_generate_v4()',
          },
          {
            name: 'user_account',
            type: 'varchar',
            isUnique: true,
          },
          {
            name: 'tier_id',
            type: 'uuid',
          },
          {
            name: 'current_balance',
            type: 'varchar',
          },
          {
            name: 'effective_bonus_apy',
            type: 'numeric',
            precision: 10,
            scale: 4,
          },
          {
            name: 'effective_multiplier',
            type: 'numeric',
            precision: 10,
            scale: 4,
          },
          {
            name: 'tier_reached_at',
            type: 'timestamptz',
          },
          {
            name: 'previous_tier_id',
            type: 'uuid',
            isNullable: true,
          },
          {
            name: 'days_in_tier',
            type: 'integer',
            default: 0,
          },
          {
            name: 'created_at',
            type: 'timestamptz',
            default: 'now()',
          },
          {
            name: 'updated_at',
            type: 'timestamptz',
            default: 'now()',
          },
        ],
      }),
      true,
    );

    // Create indexes for user_balance_tiers
    await queryRunner.createIndex(
      'user_balance_tiers',
      new TableIndex({
        name: 'IDX_user_balance_tiers_user_account',
        columnNames: ['user_account'],
      }),
    );

    await queryRunner.createIndex(
      'user_balance_tiers',
      new TableIndex({
        name: 'IDX_user_balance_tiers_tier_id',
        columnNames: ['tier_id'],
      }),
    );

    // Create foreign key for tier_id
    await queryRunner.createForeignKey(
      'user_balance_tiers',
      new TableForeignKey({
        name: 'FK_user_balance_tiers_tier_id',
        columnNames: ['tier_id'],
        referencedTableName: 'tier_interest_rates',
        referencedColumnNames: ['id'],
        onDelete: 'RESTRICT',
        onUpdate: 'CASCADE',
      }),
    );

    // Create tier_interest_rate_history table
    await queryRunner.createTable(
      new Table({
        name: 'tier_interest_rate_history',
        columns: [
          {
            name: 'id',
            type: 'uuid',
            isPrimary: true,
            default: 'uuid_generate_v4()',
          },
          {
            name: 'user_account',
            type: 'varchar',
          },
          {
            name: 'tier_id',
            type: 'uuid',
          },
          {
            name: 'tier_name',
            type: 'varchar',
            length: '100',
          },
          {
            name: 'balance_at_calculation',
            type: 'varchar',
          },
          {
            name: 'base_rate',
            type: 'numeric',
            precision: 10,
            scale: 4,
          },
          {
            name: 'tier_bonus_apy',
            type: 'numeric',
            precision: 10,
            scale: 4,
          },
          {
            name: 'tier_multiplier',
            type: 'numeric',
            precision: 10,
            scale: 4,
          },
          {
            name: 'effective_apy',
            type: 'numeric',
            precision: 10,
            scale: 4,
          },
          {
            name: 'event_type',
            type: 'varchar',
            length: '50',
          },
          {
            name: 'previous_tier_id',
            type: 'uuid',
            isNullable: true,
          },
          {
            name: 'notes',
            type: 'text',
            isNullable: true,
          },
          {
            name: 'created_at',
            type: 'timestamptz',
            default: 'now()',
          },
        ],
      }),
      true,
    );

    // Create indexes for tier_interest_rate_history
    await queryRunner.createIndex(
      'tier_interest_rate_history',
      new TableIndex({
        name: 'IDX_tier_interest_rate_history_user_account_created_at',
        columnNames: ['user_account', 'created_at'],
      }),
    );

    await queryRunner.createIndex(
      'tier_interest_rate_history',
      new TableIndex({
        name: 'IDX_tier_interest_rate_history_tier_id',
        columnNames: ['tier_id'],
      }),
    );
  }

  public async down(queryRunner: QueryRunner): Promise<void> {
    // Drop foreign key first
    await queryRunner.dropForeignKey(
      'user_balance_tiers',
      'FK_user_balance_tiers_tier_id',
    );

    // Drop indexes
    await queryRunner.dropIndex(
      'tier_interest_rate_history',
      'IDX_tier_interest_rate_history_tier_id',
    );
    await queryRunner.dropIndex(
      'tier_interest_rate_history',
      'IDX_tier_interest_rate_history_user_account_created_at',
    );
    await queryRunner.dropIndex(
      'user_balance_tiers',
      'IDX_user_balance_tiers_tier_id',
    );
    await queryRunner.dropIndex(
      'user_balance_tiers',
      'IDX_user_balance_tiers_user_account',
    );
    await queryRunner.dropIndex(
      'tier_interest_rates',
      'IDX_tier_interest_rates_min_balance',
    );
    await queryRunner.dropIndex(
      'tier_interest_rates',
      'IDX_tier_interest_rates_is_active',
    );

    // Drop tables
    await queryRunner.dropTable('tier_interest_rate_history');
    await queryRunner.dropTable('user_balance_tiers');
    await queryRunner.dropTable('tier_interest_rates');
  }
}
