import { Entity, Column, PrimaryColumn, CreateDateColumn } from 'typeorm';

@Entity()
export class Student {
  // 我们直接用学号作为主键，因为它是唯一的
  @PrimaryColumn({ type: 'varchar' })
  studentId: string;

  @Column({ type: 'varchar' })
  name: string;

  @Column({ type: 'varchar' })
  password: string;

  @CreateDateColumn()
  createdAt: Date;
}